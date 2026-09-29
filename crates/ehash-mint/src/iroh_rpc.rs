//! Optional Iroh RPC endpoint for ehash-mint.
//!
//! When the `iroh-transport` feature is enabled, this module provides a
//! `MintRpcHandler` that implements the `EhashMintService` trait over Iroh,
//! allowing mobile/remote clients to interact with the mint via P2P RPC.
//!
//! The accept loop listens for incoming Iroh connections, dispatches RPC
//! requests over bidirectional QUIC streams using a JSON-newline protocol.

use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use async_channel::Sender;
use async_trait::async_trait;
use noise_sv2::Responder;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{broadcast, Mutex};
use tracing::{debug, info, warn};

use ehash_iroh::admission::{AdmissionMode, AdmissionPolicy};
use ehash_iroh::alpn::{ALPN_EHASH_RPC_V1, ALPN_EHASH_SV2_V1};
use ehash_iroh::duplex::IrohDuplex;
use ehash_iroh::services::EhashMintService;
use ehash_iroh::types::{
    CheckPaymentRequest, CheckPaymentResponse, GenerateBolt11Request, GenerateBolt11Response,
    KeysetState, MeltExecuteRequest, MeltQuoteRequest, MeltQuoteResponse, MeltResult, PairAck,
    PairRequest, ServiceHealth, TokenBalance, TrancheBalance,
};
use ehash_iroh::conn::{Connection, Endpoint, Incoming, SendStream, RecvStream, VarInt};
use ehash_iroh::{IrohConfig, IrohEndpoint};

use ldk_node::bitcoin::hashes::Hash;
use ldk_node::lightning::ln::channelmanager::PaymentId;
use ldk_node::lightning_invoice::{Bolt11InvoiceDescription, Sha256};
use ldk_node::payment::{PaymentKind, PaymentStatus};

use cdk::mint::Mint;

use crate::keyset::KeysetLifecycleManager;
use crate::mint::QuoteManager;
use crate::sv2::listener::{BlockFoundEvent, ChainTipUpdateEvent, ShareReportEvent};

/// Validity period for Noise certificates generated for Iroh SV2 connections.
const CERT_VALIDITY_SECS: u64 = 86400;


/// Custom error codes for ehash-specific RPC errors (40xxx range).
const EHASH_ERR_KEYSET_MGR: u16 = 40001;
const EHASH_ERR_QUOTE_MGR: u16 = 40002;
const EHASH_ERR_CDK_MINT: u16 = 40003;
const EHASH_ERR_LDK_NODE: u16 = 40004;
const EHASH_ERR_INVALID_PARAMS: u16 = 40005;
const EHASH_ERR_INVALID_JSON: u16 = 40006;
const EHASH_ERR_UNKNOWN_METHOD: u16 = 40007;
const EHASH_ERR_SERIALIZATION: u16 = 40008;
/// Peer is not admitted (NodeId not in allowlist and no valid pair token presented).
const EHASH_ERR_UNAUTHORIZED: u16 = 40009;

/// Build a NUT-00 compliant error JSON response.
fn rpc_error(code: u16, detail: impl Into<String>) -> serde_json::Value {
    serde_json::json!({"detail": detail.into(), "code": code})
}

/// Convert a CDK Error into a NUT-00 compliant error response.
fn cdk_error(err: cdk_common::Error) -> serde_json::Value {
    let resp: cdk_common::error::ErrorResponse = err.into();
    serde_json::json!({"detail": resp.detail, "code": resp.code})
}

/// NUT-09 restore: returns the mint's signatures on previously signed
/// outputs, so a wallet that lost a mint/swap response can rebuild the
/// proofs from its journaled secrets.
async fn rpc_restore(mint: &Mint, params: serde_json::Value) -> serde_json::Value {
    let req = match serde_json::from_value::<cdk_common::nuts::RestoreRequest>(params) {
        Ok(req) => req,
        Err(err) => return rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid params: {err}")),
    };
    match mint.restore(req).await {
        Ok(resp) => match serde_json::to_value(resp) {
            Ok(v) => serde_json::json!({"result": v}),
            Err(e) => rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}")),
        },
        Err(err) => cdk_error(err),
    }
}

/// NUT-07 check state: lets a wallet that cannot swap a received proof (it
/// is not on its unit's Active keyset) detect a double spend.
async fn rpc_check_state(mint: &Mint, params: serde_json::Value) -> serde_json::Value {
    let req = match serde_json::from_value::<cdk_common::nuts::CheckStateRequest>(params) {
        Ok(req) => req,
        Err(err) => return rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid params: {err}")),
    };
    match mint.check_state(&req).await {
        Ok(resp) => match serde_json::to_value(resp) {
            Ok(v) => serde_json::json!({"result": v}),
            Err(e) => rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}")),
        },
        Err(err) => cdk_error(err),
    }
}

/// Handler context for processing SV2 connections received over Iroh.
///
/// Holds the authority keys and event channels needed to run the Noise
/// handshake and forward share/block/chain-tip events into the mint's
/// processing pipeline.
#[derive(Clone)]
pub struct Sv2IrohHandler {
    pub authority_public_key: [u8; 32],
    pub authority_secret_key: [u8; 32],
    pub share_tx: Sender<ShareReportEvent>,
    pub block_found_tx: Option<Sender<BlockFoundEvent>>,
    pub chain_tip_tx: Option<Sender<ChainTipUpdateEvent>>,
    pub ldk_node: Option<Arc<cdk_ldk_node::CdkLdkNode>>,
    pub handshake_timeout_secs: u64,
    pub min_difficulty_ratio: f64,
}

/// RPC handler implementing `EhashMintService` for the mint daemon.
pub struct MintRpcHandler {
    pub ldk_node: Option<Arc<cdk_ldk_node::CdkLdkNode>>,
    pub keyset_manager: Option<Arc<KeysetLifecycleManager>>,
    pub quote_manager: Option<Arc<QuoteManager>>,
    pub cdk_mint: Option<Arc<Mint>>,
}

#[async_trait]
impl EhashMintService for MintRpcHandler {
    async fn get_balance(&self) -> Result<TokenBalance> {
        match &self.keyset_manager {
            Some(km) => {
                use crate::keyset::KeysetState as Lc;

                // Keysets whose proofs still carry value: the live cohort,
                // cohorts awaiting their ratio, and cohorts in their melt window.
                let lifecycles: Vec<_> = km
                    .store()
                    .get_all()
                    .await
                    .into_iter()
                    .filter(|lc| {
                        matches!(lc.state, Lc::Active | Lc::Calculating { .. } | Lc::Melting { .. })
                    })
                    .collect();
                let ids: Vec<String> = lifecycles.iter().map(|lc| lc.keyset_id.clone()).collect();
                let supplies = km.outstanding_supplies(&ids).await;

                let tranches: Vec<TrancheBalance> = lifecycles
                    .into_iter()
                    .map(|lc| {
                        // Signed supply when readable, share-time credit otherwise.
                        let ehash = supplies
                            .as_ref()
                            .map(|s| s.get(&lc.keyset_id).copied().unwrap_or(0))
                            .unwrap_or(lc.total_issued_ehash);
                        let (keyset_state, estimated_sats) = match &lc.state {
                            Lc::Active => (ehash_iroh::KeysetState::Active, 0),
                            Lc::Calculating { started_at_height, .. } => (
                                ehash_iroh::KeysetState::Calculating {
                                    started_at_height: *started_at_height,
                                },
                                0,
                            ),
                            Lc::Melting {
                                ehash_to_sat_ratio,
                                entered_at_height,
                                ..
                            } => (
                                ehash_iroh::KeysetState::Melting {
                                    ehash_to_sat_ratio: *ehash_to_sat_ratio,
                                    expires_at_height: entered_at_height
                                        + km.config().melting_expiry_blocks,
                                },
                                (ehash as f64 * ehash_to_sat_ratio).floor() as u64,
                            ),
                            _ => (ehash_iroh::KeysetState::Expired, 0),
                        };
                        TrancheBalance {
                            tranche_index: lc.tranche_index,
                            unit: lc.unit.clone(),
                            ehash,
                            keyset_id: lc.keyset_id,
                            keyset_state,
                            estimated_sats,
                        }
                    })
                    .collect();
                Ok(TokenBalance {
                    total_ehash: tranches.iter().map(|t| t.ehash).sum(),
                    estimated_sats: tranches.iter().map(|t| t.estimated_sats).sum(),
                    tranches,
                })
            }
            None => Ok(TokenBalance {
                total_ehash: 0,
                tranches: vec![],
                estimated_sats: 0,
            }),
        }
    }

    async fn get_keyset_states(&self) -> Result<Vec<KeysetState>> {
        Ok(vec![])
    }

    async fn create_melt_quote(&self, _req: MeltQuoteRequest) -> Result<MeltQuoteResponse> {
        Ok(MeltQuoteResponse {
            quote_id: String::new(),
            amount: 0,
            fee_reserve: 0,
            expiry: 0,
        })
    }

    async fn execute_melt(&self, _req: MeltExecuteRequest) -> Result<MeltResult> {
        Ok(MeltResult {
            state: "pending".into(),
            sat_amount: 0,
            payment_preimage: None,
        })
    }

    async fn health_check(&self) -> Result<ServiceHealth> {
        Ok(ServiceHealth {
            service: "ehash-mint".into(),
            healthy: true,
            uptime_secs: 0,
            version: env!("CARGO_PKG_VERSION").into(),
        })
    }

    async fn pair(&self, _req: PairRequest) -> Result<PairAck> {
        Ok(PairAck {
            daemon_name: "ehash-mint".into(),
            node_id: String::new(),
            version: env!("CARGO_PKG_VERSION").into(),
            status: ServiceHealth {
                service: "ehash-mint".into(),
                healthy: true,
                uptime_secs: 0,
                version: env!("CARGO_PKG_VERSION").into(),
            },
            mint_node_id: None,
        })
    }

    async fn generate_bolt11(
        &self,
        req: GenerateBolt11Request,
    ) -> Result<GenerateBolt11Response> {
        let ldk = self.ldk_node.as_ref()
            .ok_or_else(|| anyhow::anyhow!("LDK node not available"))?;

        let hash_bytes: [u8; 32] = hex::decode(&req.metadata_hash_hex)
            .map_err(|e| anyhow::anyhow!("invalid metadata_hash_hex: {e}"))?
            .try_into()
            .map_err(|_| anyhow::anyhow!("metadata_hash_hex must be 32 bytes"))?;
        let btc_hash = ldk_node::bitcoin::hashes::sha256::Hash::from_byte_array(hash_bytes);
        let description = Bolt11InvoiceDescription::Hash(Sha256(btc_hash));

        let node = ldk.node();
        let invoice = node
            .bolt11_payment()
            .receive(req.amount_msat, &description, req.expiry_secs)
            .map_err(|e| anyhow::anyhow!("invoice creation failed: {e}"))?;

        let payment_hash_hex = hex::encode(invoice.payment_hash().to_byte_array());
        info!(payment_hash = %payment_hash_hex, amount_msat = req.amount_msat, "BOLT11 invoice generated via Iroh RPC");

        Ok(GenerateBolt11Response {
            bolt11: invoice.to_string(),
            payment_hash: payment_hash_hex,
        })
    }

    async fn check_payment(&self, req: CheckPaymentRequest) -> Result<CheckPaymentResponse> {
        let ldk = self.ldk_node.as_ref()
            .ok_or_else(|| anyhow::anyhow!("LDK node not available"))?;

        let hash_bytes: [u8; 32] = hex::decode(&req.payment_hash)
            .map_err(|e| anyhow::anyhow!("invalid payment_hash hex: {e}"))?
            .try_into()
            .map_err(|_| anyhow::anyhow!("payment_hash must be 32 bytes"))?;
        let payment_id = PaymentId(hash_bytes);

        let node = ldk.node();
        match node.payment(&payment_id) {
            Some(details) if details.status == PaymentStatus::Succeeded => {
                let preimage = match &details.kind {
                    PaymentKind::Bolt11 { preimage, .. }
                    | PaymentKind::Bolt11Jit { preimage, .. } => {
                        preimage.as_ref().map(|p| hex::encode(p.0))
                    }
                    _ => None,
                };
                Ok(CheckPaymentResponse {
                    settled: true,
                    preimage,
                })
            }
            _ => Ok(CheckPaymentResponse {
                settled: false,
                preimage: None,
            }),
        }
    }
}

/// Start the Iroh RPC endpoint for the mint.
///
/// Loads or generates an identity key from `config_dir`, binds the endpoint,
/// and logs the NodeId for pairing. Returns the `IrohEndpoint` so the caller
/// can spawn the accept loop via [`run_iroh_accept_loop`].
pub async fn start_iroh_endpoint(config_dir: &Path) -> Result<IrohEndpoint> {
    let config = IrohConfig::default();
    let endpoint = IrohEndpoint::bind(config_dir, &config).await?;

    info!(
        node_id = %endpoint.node_id(),
        "Iroh RPC endpoint started for ehash-mint"
    );

    Ok(endpoint)
}

/// Run the Iroh accept loop, dispatching incoming connections to the RPC handler.
///
/// This function runs forever and is meant to be spawned as a tokio task:
/// ```ignore
/// let (ep, admission) = endpoint.into_parts();
/// let admission = Arc::new(Mutex::new(admission));
/// tokio::spawn(run_iroh_accept_loop(ep, admission, handler, sv2_handler));
/// ```
///
/// The `admission` policy is the single source of truth for who may connect;
/// it is shared (via `Arc<Mutex<..>>`) with the operator surface that mints
/// pair tokens (the operator-secret-guarded HTTP `POST /v1/iroh/pair-token`
/// endpoint), so tokens
/// generated there are the same tokens this loop's `pair` path validates.
///
/// Each connection is dispatched based on its negotiated ALPN protocol.
/// If `sv2_handler` is `Some`, SV2 connections are handled via Noise handshake
/// and forwarded to the mint's share processing pipeline. Otherwise they are
/// rejected with a close frame.
pub async fn run_iroh_accept_loop(
    ep: Endpoint,
    admission: Arc<Mutex<AdmissionPolicy>>,
    handler: Arc<MintRpcHandler>,
    sv2_handler: Option<Sv2IrohHandler>,
) {
    // The admission policy is the ONLY gate on who may mint ehash or reach
    // fund-adjacent RPCs. Noise NX authenticates only the mint's static key,
    // never the client, so client identity is enforced here via the Iroh
    // NodeId allowlist.
    let open_mode = admission.lock().await.mode == AdmissionMode::Open;

    if open_mode {
        // Explicit dev/test escape hatch. Loud warning: in this mode ANY internet
        // peer can mint ehash and call fund RPCs unauthenticated.
        warn!(
            "Iroh admission mode is OPEN — ALL peers admitted without authentication. \
             This is INSECURE and must only be used for local dev/testing."
        );
    }

    info!("Iroh accept loop started (admission enforced)");

    loop {
        let incoming = match ep.accept().await {
            Some(incoming) => incoming,
            None => {
                info!("Iroh endpoint closed, exiting accept loop");
                break;
            }
        };

        // Handshake and dispatch off the accept loop, so one slow or stalled
        // QUIC handshake cannot block every other peer from connecting.
        tokio::spawn(handle_incoming(
            incoming,
            Arc::clone(&admission),
            Arc::clone(&handler),
            sv2_handler.clone(),
        ));
    }
}

static IROH_SV2_CONN_ID: AtomicU64 = AtomicU64::new(1_000_000);

/// Complete the handshake for one incoming connection and dispatch it by ALPN.
async fn handle_incoming(
    incoming: Incoming,
    admission: Arc<Mutex<AdmissionPolicy>>,
    handler: Arc<MintRpcHandler>,
    sv2_handler: Option<Sv2IrohHandler>,
) {
    // Accept the connection (complete the QUIC handshake).
    let mut accepting = match incoming.accept() {
        Ok(accepting) => accepting,
        Err(err) => {
            warn!("Failed to accept incoming connection: {err:#}");
            return;
        }
    };

    // Determine the ALPN before completing the full handshake.
    let alpn = match accepting.alpn().await {
        Ok(alpn) => alpn,
        Err(err) => {
            warn!("Failed to read ALPN from connection: {err:#}");
            return;
        }
    };

    // Complete the handshake to get a full Connection.
    let conn: Connection = match accepting.await {
        Ok(conn) => conn,
        Err(err) => {
            warn!("Connection handshake failed: {err:#}");
            return;
        }
    };

    let remote_id = conn.remote_id();
    let remote_id_str = remote_id.to_string();
    debug!(remote = %remote_id, alpn = %String::from_utf8_lossy(&alpn), "Accepted connection");

    if alpn == ALPN_EHASH_RPC_V1 {
        // RPC connections carry the `pair` bootstrap method, which lets an
        // as-yet-unadmitted peer present a valid pair token to add itself to
        // the allowlist. We therefore admit the CONNECTION and gate each
        // method inside `dispatch_rpc_request`: everything except `pair`
        // requires the peer to already be admitted.
        let handler = Arc::clone(&handler);
        let admission = Arc::clone(&admission);
        tokio::spawn(async move {
            if let Err(err) = handle_rpc_connection(conn, handler, admission, remote_id_str).await {
                debug!(remote = %remote_id, "RPC connection ended: {err:#}");
            }
        });
    } else if alpn == ALPN_EHASH_SV2_V1 {
        // SV2 connections submit ShareReport/BlockFoundReport frames that
        // mint ehash. There is no in-band pairing on this path, so the peer
        // MUST already be admitted (allowlist) or in Open dev mode. Enforce
        // BEFORE handing off to the Noise handshake / share pipeline.
        let admitted = admission.lock().await.allows(&remote_id_str);
        if !admitted {
            warn!(remote = %remote_id, "SV2 over Iroh: peer not admitted, rejecting");
            conn.close(VarInt::from_u32(3), b"unauthorized");
            return;
        }
        if let Some(ref sv2) = sv2_handler {
            let sv2 = sv2.clone();
            let connection_id = IROH_SV2_CONN_ID.fetch_add(1, Ordering::Relaxed);
            info!(remote = %remote_id, connection_id, "SV2 connection over Iroh (admitted)");
            tokio::spawn(async move {
                if let Err(e) = handle_sv2_iroh_connection(conn, connection_id, sv2).await {
                    debug!(connection_id, "Iroh SV2 connection ended: {e:#}");
                }
            });
        } else {
            info!(remote = %remote_id, "SV2 over Iroh not configured, rejecting");
            conn.close(VarInt::from_u32(1), b"sv2 not configured");
        }
    } else {
        warn!(
            remote = %remote_id,
            alpn = %String::from_utf8_lossy(&alpn),
            "Unknown ALPN protocol, closing connection"
        );
        conn.close(VarInt::from_u32(2), b"unknown alpn");
    }
}

/// Handle an RPC connection by accepting bidirectional streams and dispatching
/// JSON-newline requests to the appropriate handler method.
async fn handle_rpc_connection(
    conn: Connection,
    handler: Arc<MintRpcHandler>,
    admission: Arc<Mutex<AdmissionPolicy>>,
    remote_id: String,
) -> Result<()> {
    loop {
        let (send, recv) = conn.accept_bi().await?;
        let handler = Arc::clone(&handler);
        let admission = Arc::clone(&admission);
        let remote_id = remote_id.clone();

        tokio::spawn(async move {
            if let Err(err) = handle_rpc_stream(send, recv, handler, admission, remote_id).await {
                debug!("RPC stream error: {err:#}");
            }
        });
    }
}

/// Handle a single RPC request/response on a bidirectional stream.
///
/// Protocol: client sends a single JSON line, server responds with a single JSON line.
/// Format: `{"method": "<name>", "params": <value>}\n`
/// Response: `{"result": <value>}\n` on success, or `{"detail": "<message>", "code": <int>}\n` on error (NUT-00)
async fn handle_rpc_stream(
    mut send: SendStream,
    recv: RecvStream,
    handler: Arc<MintRpcHandler>,
    admission: Arc<Mutex<AdmissionPolicy>>,
    remote_id: String,
) -> Result<()> {
    let mut reader = BufReader::new(recv);
    let mut line = String::new();
    reader.read_line(&mut line).await?;

    if line.is_empty() {
        // Client closed without sending anything.
        return Ok(());
    }

    let response = dispatch_rpc_request(&line, &handler, &admission, &remote_id).await;

    let mut response_bytes = serde_json::to_vec(&response)?;
    response_bytes.push(b'\n');
    send.write_all(&response_bytes).await?;
    send.finish()?;

    Ok(())
}

/// Parse a JSON-newline RPC request and dispatch to the appropriate handler method.
///
/// Returns a JSON value to be sent back as the response.
async fn dispatch_rpc_request(
    line: &str,
    handler: &MintRpcHandler,
    admission: &Mutex<AdmissionPolicy>,
    remote_id: &str,
) -> serde_json::Value {
    // Parse the request envelope.
    let envelope: serde_json::Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(err) => {
            return rpc_error(EHASH_ERR_INVALID_JSON, format!("invalid JSON: {err}"));
        }
    };

    let method = match envelope.get("method").and_then(|m| m.as_str()) {
        Some(m) => m,
        None => {
            return rpc_error(EHASH_ERR_INVALID_PARAMS, "missing or invalid 'method' field");
        }
    };

    let params = envelope.get("params").cloned().unwrap_or(serde_json::Value::Null);

    // Admission gate. `pair` is the ONLY method reachable by an unadmitted peer:
    // it validates a one-time pair token (bound to this connection's real Iroh
    // NodeId) and, on success, adds the peer to the allowlist. Every other
    // method — including every fund-adjacent one (mint_tokens, swap, execute_melt,
    // generate_bolt11, …) — requires the peer to already be admitted.
    if method != "pair" && !admission.lock().await.allows(remote_id) {
        warn!(remote = %remote_id, method, "Rejecting RPC from unadmitted peer");
        return rpc_error(
            EHASH_ERR_UNAUTHORIZED,
            "peer not admitted: pair with a valid token before calling this method",
        );
    }

    match method {
        "pair" => {
            // Bootstrap: validate the pair token against THIS connection's Iroh
            // NodeId (never a client-supplied id), adding the peer to the
            // allowlist on success. This is how a new miner/mobile client first
            // gets admitted.
            match serde_json::from_value::<PairRequest>(params) {
                Ok(req) => {
                    let admitted = admission
                        .lock()
                        .await
                        .validate_pair_token(&req.pair_token, remote_id);
                    if admitted {
                        info!(remote = %remote_id, "Peer paired successfully via Iroh RPC");
                        match handler.pair(req).await {
                            Ok(resp) => serde_json::to_value(resp).unwrap_or_else(|e| {
                                rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}"))
                            }),
                            Err(err) => rpc_error(EHASH_ERR_CDK_MINT, format!("{err:#}")),
                        }
                    } else {
                        warn!(remote = %remote_id, "Pair token validation failed");
                        rpc_error(EHASH_ERR_UNAUTHORIZED, "invalid or expired pair token")
                    }
                }
                Err(err) => rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid params: {err}")),
            }
        }
        "generate_bolt11" => {
            match serde_json::from_value::<GenerateBolt11Request>(params) {
                Ok(req) => match handler.generate_bolt11(req).await {
                    Ok(resp) => serde_json::to_value(resp).unwrap_or_else(|e| {
                        rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}"))
                    }),
                    Err(err) => rpc_error(EHASH_ERR_LDK_NODE, format!("{err:#}")),
                },
                Err(err) => rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid params: {err}")),
            }
        }
        "check_payment" => {
            match serde_json::from_value::<CheckPaymentRequest>(params) {
                Ok(req) => match handler.check_payment(req).await {
                    Ok(resp) => serde_json::to_value(resp).unwrap_or_else(|e| {
                        rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}"))
                    }),
                    Err(err) => rpc_error(EHASH_ERR_LDK_NODE, format!("{err:#}")),
                },
                Err(err) => rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid params: {err}")),
            }
        }
        "health_check" => {
            match handler.health_check().await {
                Ok(resp) => serde_json::to_value(resp).unwrap_or_else(|e| {
                    rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}"))
                }),
                Err(err) => rpc_error(EHASH_ERR_CDK_MINT, format!("{err:#}")),
            }
        }
        "get_balance" => {
            match handler.get_balance().await {
                Ok(resp) => serde_json::to_value(resp).unwrap_or_else(|e| {
                    rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}"))
                }),
                Err(err) => rpc_error(EHASH_ERR_KEYSET_MGR, format!("{err:#}")),
            }
        }
        "get_keyset_states" => {
            match handler.get_keyset_states().await {
                Ok(resp) => serde_json::to_value(resp).unwrap_or_else(|e| {
                    rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}"))
                }),
                Err(err) => rpc_error(EHASH_ERR_KEYSET_MGR, format!("{err:#}")),
            }
        }
        "get_keysets_lifecycle" => {
            match &handler.keyset_manager {
                Some(km) => {
                    let store = km.store();
                    let lifecycles = store.get_all().await;
                    let ids: Vec<String> =
                        lifecycles.iter().map(|lc| lc.keyset_id.clone()).collect();
                    let supplies = km.outstanding_supplies(&ids).await;
                    let keysets: Vec<serde_json::Value> = lifecycles
                        .into_iter()
                        .map(|lifecycle| {
                            let outstanding_ehash = supplies
                                .as_ref()
                                .map(|s| s.get(&lifecycle.keyset_id).copied().unwrap_or(0));
                            let (melt_info, redeemed_ehash) = if let crate::keyset::KeysetState::Melting {
                                ehash_to_sat_ratio,
                                available_sats,
                                min_melt_sats,
                                entered_at_height,
                                bucketed_keysets,
                                paid_out_sats,
                                redeemed_ehash,
                                ..
                            } = &lifecycle.state
                            {
                                let remaining_sats = available_sats.saturating_sub(*paid_out_sats);
                                let expires_at_height = entered_at_height + km.config().melting_expiry_blocks;
                                (
                                    Some(serde_json::json!({
                                        "ehash_to_sat_ratio": *ehash_to_sat_ratio,
                                        "available_sats": *available_sats,
                                        "remaining_sats": remaining_sats,
                                        "min_melt_sats": *min_melt_sats,
                                        "entered_at_height": *entered_at_height,
                                        "expires_at_height": expires_at_height,
                                        "bucketed_keysets": bucketed_keysets,
                                    })),
                                    *redeemed_ehash,
                                )
                            } else {
                                (None, 0u64)
                            };
                            serde_json::json!({
                                "keyset_id": lifecycle.keyset_id,
                                "state": lifecycle.state.name(),
                                "tranche_index": lifecycle.tranche_index,
                                "unit": lifecycle.unit,
                                "total_issued_ehash": lifecycle.total_issued_ehash,
                                "outstanding_ehash": outstanding_ehash,
                                "redeemed_ehash": redeemed_ehash,
                                "melt_info": melt_info,
                            })
                        })
                        .collect();
                    serde_json::json!({"result": keysets})
                }
                None => rpc_error(EHASH_ERR_KEYSET_MGR, "keyset manager not available"),
            }
        }
        "get_tranches" => {
            match &handler.keyset_manager {
                Some(km) => {
                    let tranches = km.tranches();
                    let config = km.config();
                    let min_weight = tranches.iter().map(|t| t.weight).min().unwrap_or(1).max(1);
                    const MAX_TARGET_DIFFICULTY: f64 = (1u64 << 48) as f64;
                    const TIER_LABELS: &[&str] = &["Iron", "Bronze", "Silver", "Gold", "Firstfruit"];

                    let entries: Vec<serde_json::Value> = tranches
                        .iter()
                        .enumerate()
                        .map(|(i, t)| {
                            let tier_label = TIER_LABELS.get(i).copied().unwrap_or("Custom");
                            let payout_multiplier = t.weight as f64 / min_weight as f64;
                            let difficulty_min = (t.floor * MAX_TARGET_DIFFICULTY) as u64;
                            let difficulty_max = (t.ceiling * MAX_TARGET_DIFFICULTY) as u64;
                            let range_fraction = t.ceiling - t.floor;
                            serde_json::json!({
                                "index": i,
                                "unit": crate::mint::cdk_mint::tranche_unit_name(i),
                                "raw": {
                                    "floor": t.floor,
                                    "ceiling": t.ceiling,
                                    "base_reward": t.base_reward,
                                    "weight": t.weight,
                                },
                                "display": {
                                    "tier_label": tier_label,
                                    "payout_multiplier": payout_multiplier,
                                    "difficulty_min": difficulty_min,
                                    "difficulty_max": difficulty_max,
                                    "range_fraction": range_fraction,
                                },
                            })
                        })
                        .collect();

                    let global = serde_json::json!({
                        "num_tranches": tranches.len(),
                        "mint_fee_percent": config.mint_fee_percent,
                        "melting_expiry_blocks": config.melting_expiry_blocks,
                        "ln_liquidity_threshold_sats": config.ln_liquidity_threshold_sats,
                        "min_melt_sats": config.default_min_melt_sats,
                        "coinbase_maturity_blocks": config.coinbase_maturity_blocks,
                    });

                    serde_json::json!({"result": {"tranches": entries, "global": global}})
                }
                None => rpc_error(EHASH_ERR_KEYSET_MGR, "keyset manager not available"),
            }
        }
        "query_quotes_by_pubkey" => {
            match &handler.quote_manager {
                Some(qm) => {
                    let pubkey = params.get("pubkey").and_then(|v| v.as_str()).unwrap_or("");
                    let state_filter = params.get("state").and_then(|v| v.as_str());
                    let unit_filter = params.get("unit").and_then(|v| v.as_str());

                    if pubkey.is_empty() {
                        rpc_error(EHASH_ERR_INVALID_PARAMS, "missing required param: pubkey")
                    } else {
                        let quotes = qm.get_quotes_for_pubkey(pubkey).await;
                        // Apply state filter if provided
                        let filtered: Vec<serde_json::Value> = quotes
                            .into_iter()
                            .filter(|q| {
                                let state_ok = match state_filter {
                                    Some(s) => q.status.to_string().eq_ignore_ascii_case(s),
                                    None => true,
                                };
                                let unit_ok = match unit_filter {
                                    Some(u) => crate::http::unit_filter_matches(u, &q.unit),
                                    None => true,
                                };
                                state_ok && unit_ok
                            })
                            .map(|q| serde_json::json!({
                                // `quote`/`unit`/`state` match the NUT-28 quote
                                // shape wallets deserialize; `quote_id` and
                                // `status` are kept for existing callers.
                                "quote": q.quote_id,
                                "unit": q.unit,
                                "state": q.status.to_string(),
                                "expiry": q.expires_at,
                                "quote_id": q.quote_id,
                                "pubkey": q.pubkey_hex,
                                "amount": q.amount,
                                "created_at": q.created_at,
                                "expires_at": q.expires_at,
                                "status": q.status.to_string(),
                                "share_hash": q.share_hash_hex,
                                "block_found": q.block_found,
                                "tranche_index": q.tranche_index,
                            }))
                            .collect();
                        serde_json::json!({"result": filtered})
                    }
                }
                None => rpc_error(EHASH_ERR_QUOTE_MGR, "quote manager not available"),
            }
        }
        "create_melt_quote" => {
            match &handler.keyset_manager {
                Some(km) => {
                    let keyset_id = params.get("keyset_id").and_then(|v| v.as_str()).unwrap_or("");
                    let amount = params.get("amount").and_then(|v| v.as_u64()).unwrap_or(0);
                    let request = params.get("request").and_then(|v| v.as_str()).unwrap_or("");

                    if keyset_id.is_empty() || amount == 0 || request.is_empty() {
                        rpc_error(EHASH_ERR_INVALID_PARAMS, "missing required params: keyset_id, amount, request")
                    } else {
                        let keyset_id_owned = keyset_id.to_string();
                        // Validate the keyset is in melting state and get melt info
                        match km.get_melt_info(&keyset_id_owned).await {
                            Ok(Some(melt_info)) => {
                                let sat_amount = (amount as f64 * melt_info.ehash_to_sat_ratio) as u64;
                                if sat_amount < melt_info.min_melt_sats {
                                    rpc_error(EHASH_ERR_INVALID_PARAMS, format!(
                                        "output {} sats below minimum {} sats",
                                        sat_amount, melt_info.min_melt_sats
                                    ))
                                } else if sat_amount > melt_info.remaining_sats {
                                    rpc_error(EHASH_ERR_INVALID_PARAMS, format!(
                                        "output {} sats exceeds remaining {} sats",
                                        sat_amount, melt_info.remaining_sats
                                    ))
                                } else {
                                    // Return a quote stub — full CDK melt quote integration pending
                                    let quote_id = format!("mq_{}", hex::encode(&keyset_id.as_bytes()[..8.min(keyset_id.len())]));
                                    let expiry = SystemTime::now()
                                        .duration_since(UNIX_EPOCH)
                                        .unwrap_or_default()
                                        .as_secs() as i64 + 3600;
                                    serde_json::json!({"result": {
                                        "quote_id": quote_id,
                                        "amount": sat_amount,
                                        "fee_reserve": 0,
                                        "expiry": expiry,
                                    }})
                                }
                            }
                            Ok(None) => rpc_error(EHASH_ERR_KEYSET_MGR, "keyset not in Melting state"),
                            Err(e) => rpc_error(EHASH_ERR_KEYSET_MGR, format!("{e:#}")),
                        }
                    }
                }
                None => rpc_error(EHASH_ERR_KEYSET_MGR, "keyset manager not available"),
            }
        }
        "execute_melt" => {
            match &handler.cdk_mint {
                Some(mint) => {
                    // Deserialize as MeltRequest<String> then convert to MeltRequest<QuoteId>
                    match serde_json::from_value::<cdk_common::nuts::MeltRequest<String>>(params) {
                        Ok(req_str) => {
                            match cdk_common::nuts::MeltRequest::<cdk::mint::QuoteId>::try_from(req_str) {
                                Ok(req) => {
                                    match mint.melt(&req).await {
                                        Ok(pending) => {
                                            // Wait for the melt to complete
                                            match pending.await {
                                                Ok(resp) => match serde_json::to_value(resp) {
                                                    Ok(v) => serde_json::json!({"result": v}),
                                                    Err(e) => rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}")),
                                                },
                                                Err(err) => cdk_error(err),
                                            }
                                        }
                                        Err(err) => cdk_error(err),
                                    }
                                }
                                Err(err) => rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid quote: {err}")),
                            }
                        }
                        Err(err) => rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid params: {err}")),
                    }
                }
                None => rpc_error(EHASH_ERR_CDK_MINT, "CDK mint not available"),
            }
        }
        "melt_preview" => {
            match &handler.keyset_manager {
                Some(km) => {
                    let keyset_id = params.get("keyset_id").and_then(|v| v.as_str()).unwrap_or("");
                    let amount = params.get("amount").and_then(|v| v.as_u64()).unwrap_or(0);

                    if keyset_id.is_empty() || amount == 0 {
                        rpc_error(EHASH_ERR_INVALID_PARAMS, "missing required params: keyset_id, amount")
                    } else {
                        let keyset_id_owned = keyset_id.to_string();
                        match km.get_melt_info(&keyset_id_owned).await {
                            Ok(Some(melt_info)) => {
                                let sat_amount = (amount as f64 * melt_info.ehash_to_sat_ratio) as u64;
                                let (allowed, reason) = if sat_amount < melt_info.min_melt_sats {
                                    (false, Some(format!(
                                        "output {} sats below minimum {} sats",
                                        sat_amount, melt_info.min_melt_sats
                                    )))
                                } else if sat_amount > melt_info.remaining_sats {
                                    (false, Some(format!(
                                        "output {} sats exceeds remaining {} sats",
                                        sat_amount, melt_info.remaining_sats
                                    )))
                                } else {
                                    (true, None::<String>)
                                };
                                serde_json::json!({"result": {
                                    "keyset_id": keyset_id,
                                    "ehash_amount": amount,
                                    "sat_amount": sat_amount,
                                    "ehash_to_sat_ratio": melt_info.ehash_to_sat_ratio,
                                    "allowed": allowed,
                                    "reason": reason,
                                }})
                            }
                            Ok(None) => {
                                serde_json::json!({"result": {
                                    "keyset_id": keyset_id,
                                    "ehash_amount": amount,
                                    "sat_amount": 0,
                                    "ehash_to_sat_ratio": 0.0,
                                    "allowed": false,
                                    "reason": "keyset not in Melting state",
                                }})
                            }
                            Err(e) => rpc_error(EHASH_ERR_KEYSET_MGR, format!("{e:#}")),
                        }
                    }
                }
                None => rpc_error(EHASH_ERR_KEYSET_MGR, "keyset manager not available"),
            }
        }
        "get_keysets" => {
            match &handler.cdk_mint {
                Some(mint) => {
                    let resp = mint.keysets();
                    match serde_json::to_value(resp) {
                        Ok(v) => serde_json::json!({"result": v}),
                        Err(e) => rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}")),
                    }
                }
                None => rpc_error(EHASH_ERR_CDK_MINT, "CDK mint not available"),
            }
        }
        "get_keys" => {
            match &handler.cdk_mint {
                Some(mint) => {
                    let resp = mint.pubkeys();
                    match serde_json::to_value(resp) {
                        Ok(v) => serde_json::json!({"result": v}),
                        Err(e) => rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}")),
                    }
                }
                None => rpc_error(EHASH_ERR_CDK_MINT, "CDK mint not available"),
            }
        }
        "get_keyset_keys" => {
            match &handler.cdk_mint {
                Some(mint) => {
                    let keyset_id_str = match params.get("keyset_id").and_then(|v| v.as_str()) {
                        Some(s) => s,
                        None => return rpc_error(EHASH_ERR_INVALID_PARAMS, "missing required param: keyset_id"),
                    };
                    let keyset_id = match keyset_id_str.parse::<cdk_common::nuts::Id>() {
                        Ok(id) => id,
                        Err(e) => return rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid keyset_id: {e}")),
                    };
                    match mint.keyset_pubkeys(&keyset_id) {
                        Ok(resp) => match serde_json::to_value(resp) {
                            Ok(v) => serde_json::json!({"result": v}),
                            Err(e) => rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}")),
                        },
                        Err(err) => cdk_error(err),
                    }
                }
                None => rpc_error(EHASH_ERR_CDK_MINT, "CDK mint not available"),
            }
        }
        "mint_tokens" => {
            match &handler.cdk_mint {
                Some(mint) => {
                    // Deserialize as MintRequest<String> then convert to MintRequest<QuoteId>
                    match serde_json::from_value::<cdk_common::nuts::MintRequest<String>>(params) {
                        Ok(req_str) => {
                            match cdk_common::nuts::MintRequest::<cdk::mint::QuoteId>::try_from(req_str) {
                                Ok(req) => {
                                    match mint.process_mint_request(cdk::mint::MintInput::Single(req)).await {
                                        Ok(resp) => match serde_json::to_value(resp) {
                                            Ok(v) => serde_json::json!({"result": v}),
                                            Err(e) => rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}")),
                                        },
                                        Err(err) => cdk_error(err),
                                    }
                                }
                                Err(err) => rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid quote_id: {err}")),
                            }
                        }
                        Err(err) => rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid params: {err}")),
                    }
                }
                None => rpc_error(EHASH_ERR_CDK_MINT, "CDK mint not available"),
            }
        }
        "swap" => {
            match &handler.cdk_mint {
                Some(mint) => {
                    match serde_json::from_value::<cdk_common::nuts::SwapRequest>(params) {
                        Ok(req) => {
                            // Swap guard: inputs must be on their unit's Active keyset.
                            if let Some(km) = &handler.keyset_manager {
                                let ids = req.inputs().iter().map(|p| &p.keyset_id);
                                if let Err(e) = crate::mint::cohort_signatory::check_swap_inputs(km.store(), ids).await {
                                    tracing::info!(keyset_id = %e.keyset_id, "Swap refused: input keyset not Active");
                                    return e.to_json();
                                }
                            }
                            match mint.process_swap_request(req).await {
                                Ok(resp) => match serde_json::to_value(resp) {
                                    Ok(v) => serde_json::json!({"result": v}),
                                    Err(e) => rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}")),
                                },
                                Err(err) => cdk_error(err),
                            }
                        }
                        Err(err) => rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid params: {err}")),
                    }
                }
                None => rpc_error(EHASH_ERR_CDK_MINT, "CDK mint not available"),
            }
        }
        "restore" => match &handler.cdk_mint {
            Some(mint) => rpc_restore(mint, params).await,
            None => rpc_error(EHASH_ERR_CDK_MINT, "CDK mint not available"),
        },
        "check_state" => match &handler.cdk_mint {
            Some(mint) => rpc_check_state(mint, params).await,
            None => rpc_error(EHASH_ERR_CDK_MINT, "CDK mint not available"),
        },
        "get_mint_quote" => {
            match &handler.cdk_mint {
                Some(mint) => {
                    let quote_id_str = match params.get("quote_id").and_then(|v| v.as_str()) {
                        Some(s) => s,
                        None => return rpc_error(EHASH_ERR_INVALID_PARAMS, "missing required param: quote_id"),
                    };
                    let quote_id = match cdk::mint::QuoteId::from_str(quote_id_str) {
                        Ok(id) => id,
                        Err(e) => return rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid quote_id: {e}")),
                    };
                    match mint.check_mint_quote(&quote_id).await {
                        Ok(resp) => match serde_json::to_value(resp) {
                            Ok(v) => serde_json::json!({"result": v}),
                            Err(e) => rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}")),
                        },
                        Err(err) => cdk_error(err),
                    }
                }
                None => rpc_error(EHASH_ERR_CDK_MINT, "CDK mint not available"),
            }
        }
        "get_info" => {
            match &handler.cdk_mint {
                Some(mint) => match mint.mint_info().await {
                    Ok(info) => {
                        let now = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs();
                        let info = info.time(now);
                        match serde_json::to_value(info) {
                            Ok(v) => serde_json::json!({"result": v}),
                            Err(e) => rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}")),
                        }
                    }
                    Err(err) => cdk_error(err),
                },
                None => rpc_error(EHASH_ERR_CDK_MINT, "CDK mint not available"),
            }
        }
        "mint_tokens_batch" => {
            match &handler.cdk_mint {
                Some(mint) => {
                    match serde_json::from_value::<cdk_common::BatchMintRequest<cdk::mint::QuoteId>>(params) {
                        Ok(req) => match mint.process_mint_request(cdk::mint::MintInput::Batch(req)).await {
                            Ok(resp) => match serde_json::to_value(resp) {
                                Ok(v) => serde_json::json!({"result": v}),
                                Err(e) => rpc_error(EHASH_ERR_SERIALIZATION, format!("serialization error: {e}")),
                            },
                            Err(err) => cdk_error(err),
                        },
                        Err(err) => rpc_error(EHASH_ERR_INVALID_PARAMS, format!("invalid params: {err}")),
                    }
                }
                None => rpc_error(EHASH_ERR_CDK_MINT, "CDK mint not available"),
            }
        }
        other => {
            rpc_error(EHASH_ERR_UNKNOWN_METHOD, format!("unknown method: {other}"))
        }
    }
}

/// Handle an SV2 connection received over Iroh.
///
/// Accepts a bidirectional QUIC stream, wraps it in `IrohDuplex`, performs
/// the Noise NX handshake, and enters the standard SV2 transport loop.
async fn handle_sv2_iroh_connection(
    conn: Connection,
    connection_id: u64,
    sv2: Sv2IrohHandler,
) -> Result<()> {
    // Accept a bidirectional stream from the miner/JDC.
    let (send, recv) = conn.accept_bi().await?;

    // Wrap in IrohDuplex and split into AsyncRead + AsyncWrite halves.
    let duplex = IrohDuplex::new(send, recv);
    let (reader, writer) = duplex.into_split();

    // Create a fresh Noise responder from the authority keypair.
    let responder = Responder::from_authority_kp(
        &sv2.authority_public_key,
        &sv2.authority_secret_key,
        Duration::from_secs(CERT_VALIDITY_SECS),
    )
    .map_err(|e| anyhow::anyhow!("Failed to create Noise responder: {:?}", e))?;

    // Create a shutdown broadcast channel. The sender is held locally; when this
    // task exits the sender drops and the receiver resolves. For Iroh connections
    // we rely on QUIC connection close / EOF to terminate the read loop rather
    // than an external shutdown signal.
    let (_shutdown_tx, mut shutdown_rx) = broadcast::channel::<()>(1);

    // Delegate to the generic Noise connection handler shared with the TCP path.
    crate::sv2::noise_listener::handle_noise_connection(
        connection_id,
        reader,
        writer,
        responder,
        sv2.share_tx,
        sv2.block_found_tx,
        sv2.chain_tip_tx,
        sv2.ldk_node,
        &mut shutdown_rx,
        sv2.handshake_timeout_secs,
        sv2.min_difficulty_ratio,
    )
    .await
    .map_err(|e| anyhow::anyhow!("{e}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mint::cdk_mint::{tranche_unit, EhashCdkMint};
    use cdk_common::amount::SplitTarget;
    use cdk_common::{Amount, PreMintSecrets};

    async fn test_mint() -> (EhashCdkMint, cdk_common::Id, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "ehash-restore-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::MintConfig {
            listen_host: "127.0.0.1".to_string(),
            listen_port: 0,
            name: "restore test".to_string(),
            description: "restore test".to_string(),
            base_reward: 1_000,
            block_bonus_multiplier: 100,
            quote_expiry_secs: 86400,
            mint_seed: None,
        };
        let mint = EhashCdkMint::new(config, 1, dir.join("mint.db"), [5u8; 32])
            .await
            .unwrap();
        let keyset_id = mint
            .mint()
            .keysets()
            .keysets
            .iter()
            .find(|k| k.unit == tranche_unit(0) && k.active)
            .unwrap()
            .id;
        (mint, keyset_id, dir)
    }

    fn premint(keyset_id: cdk_common::Id, amount: u64) -> PreMintSecrets {
        let amounts: Vec<u64> = (0..32).map(|i| 1u64 << i).collect();
        PreMintSecrets::random(
            keyset_id,
            Amount::from(amount),
            &SplitTarget::default(),
            &(0, amounts).into(),
        )
        .unwrap()
    }

    /// A swap whose response is lost can be recovered: restore returns the
    /// same signatures for the swap outputs, and nothing for outputs the
    /// mint never signed.
    #[tokio::test]
    async fn restore_returns_signatures_of_a_lost_swap() {
        let (mint, keyset_id, dir) = test_mint().await;
        let cdk = mint.mint().clone();

        let input = premint(keyset_id, 21);
        let sigs = cdk.blind_sign(input.blinded_messages()).await.unwrap();
        let keys = cdk.keyset_pubkeys(&keyset_id).unwrap().keysets[0].keys.clone();
        let proofs =
            cdk_common::dhke::construct_proofs(sigs, input.rs(), input.secrets(), &keys).unwrap();

        let outputs = premint(keyset_id, 21);
        let swap = cdk
            .process_swap_request(cdk_common::nuts::SwapRequest::new(
                proofs,
                outputs.blinded_messages(),
            ))
            .await
            .unwrap();

        let resp = rpc_restore(
            &cdk,
            serde_json::json!({ "outputs": outputs.blinded_messages() }),
        )
        .await;
        let restored: cdk_common::nuts::RestoreResponse =
            serde_json::from_value(resp["result"].clone()).unwrap();
        assert_eq!(restored.outputs, outputs.blinded_messages());
        assert_eq!(restored.signatures, swap.signatures);

        let unknown = premint(keyset_id, 5);
        let resp = rpc_restore(
            &cdk,
            serde_json::json!({ "outputs": unknown.blinded_messages() }),
        )
        .await;
        let restored: cdk_common::nuts::RestoreResponse =
            serde_json::from_value(resp["result"].clone()).unwrap();
        assert!(restored.signatures.is_empty());

        let resp = rpc_restore(&cdk, serde_json::json!({ "bogus": 1 })).await;
        assert_eq!(resp["code"], EHASH_ERR_INVALID_PARAMS);

        let _ = std::fs::remove_dir_all(dir);
    }

    /// check_state reports a proof unspent, then spent after a swap.
    #[tokio::test]
    async fn check_state_reports_spent_proofs() {
        let (mint, keyset_id, dir) = test_mint().await;
        let cdk = mint.mint().clone();

        let input = premint(keyset_id, 8);
        let sigs = cdk.blind_sign(input.blinded_messages()).await.unwrap();
        let keys = cdk.keyset_pubkeys(&keyset_id).unwrap().keysets[0].keys.clone();
        let proofs =
            cdk_common::dhke::construct_proofs(sigs, input.rs(), input.secrets(), &keys).unwrap();
        let ys: Vec<_> = proofs.iter().map(|p| p.y().unwrap()).collect();
        let states = |resp: serde_json::Value| {
            let r: cdk_common::nuts::CheckStateResponse =
                serde_json::from_value(resp["result"].clone()).unwrap();
            r.states.into_iter().map(|s| s.state).collect::<Vec<_>>()
        };

        let resp = rpc_check_state(&cdk, serde_json::json!({ "Ys": ys })).await;
        assert!(states(resp)
            .iter()
            .all(|s| *s == cdk_common::nuts::State::Unspent));

        cdk.process_swap_request(cdk_common::nuts::SwapRequest::new(
            proofs,
            premint(keyset_id, 8).blinded_messages(),
        ))
        .await
        .unwrap();
        let resp = rpc_check_state(&cdk, serde_json::json!({ "Ys": ys })).await;
        assert!(states(resp)
            .iter()
            .all(|s| *s == cdk_common::nuts::State::Spent));

        let resp = rpc_check_state(&cdk, serde_json::json!({ "bogus": 1 })).await;
        assert_eq!(resp["code"], EHASH_ERR_INVALID_PARAMS);

        let _ = std::fs::remove_dir_all(dir);
    }
}

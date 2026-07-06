use ehash_core::EhashPubkey;

use crate::error::Error;

/// Generate a new secp256k1 keypair and return the public key as a bech32m "hpub1" string.
#[uniffi::export]
pub fn generate_hpub() -> String {
    let secret = k256::SecretKey::random(&mut rand::thread_rng());
    let pubkey_point = secret.public_key();
    let sec1_bytes = pubkey_point.to_sec1_bytes();
    let mut bytes = [0u8; 33];
    bytes.copy_from_slice(&sec1_bytes);
    let ehash_pubkey = EhashPubkey::new(bytes).expect("compressed pubkey is always valid");
    ehash_pubkey.to_bech32()
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ConnectPayload {
    pub node_ticket: String,
    pub pair_token: String,
    pub mint_node_id: Option<String>,
}

/// Parse an ehash QR code into its connect payload.
#[uniffi::export]
pub fn parse_connect_qr(qr_string: &str) -> Result<ConnectPayload, Error> {
    ConnectPayload::from_qr(qr_string)
}

impl ConnectPayload {
    pub fn from_qr(qr_string: &str) -> Result<Self, Error> {
        let url = url::Url::parse(qr_string)
            .map_err(|e| Error::InvalidQr(format!("Invalid URL: {}", e)))?;

        if url.scheme() != "ehash" {
            return Err(Error::InvalidQr(format!("Expected scheme 'ehash', got '{}'", url.scheme())));
        }

        if url.host_str() != Some("connect") {
            return Err(Error::InvalidQr(format!("Expected host 'connect', got {:?}", url.host_str())));
        }

        let mut ticket = None;
        let mut pair = None;
        let mut mint = None;
        for (key, value) in url.query_pairs() {
            match key.as_ref() {
                "ticket" => ticket = Some(value.to_string()),
                "pair" => pair = Some(value.to_string()),
                "mint" => mint = Some(value.to_string()),
                _ => {}
            }
        }

        let node_ticket = ticket.ok_or_else(|| Error::InvalidQr("Missing 'ticket' parameter".to_string()))?;
        let pair_token = pair.ok_or_else(|| Error::InvalidQr("Missing 'pair' parameter".to_string()))?;

        if pair_token.len() != 64 {
            return Err(Error::InvalidQr(format!("Pair token must be 64 hex chars, got {}", pair_token.len())));
        }
        hex::decode(&pair_token).map_err(|_| Error::InvalidQr("Pair token is not valid hex".to_string()))?;

        Ok(Self { node_ticket, pair_token, mint_node_id: mint })
    }

    pub fn to_qr_string(node_ticket: &str, pair_token: &str, mint_node_id: Option<&str>) -> String {
        let base = format!("ehash://connect?ticket={}&pair={}", node_ticket, pair_token);
        match mint_node_id {
            Some(mint) => format!("{}&mint={}", base, mint),
            None => base,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_valid_qr() {
        let ticket = "nodeticket1example";
        let pair = "a".repeat(64);
        let qr = format!("ehash://connect?ticket={}&pair={}", ticket, pair);
        let payload = ConnectPayload::from_qr(&qr).unwrap();
        assert_eq!(payload.node_ticket, ticket);
        assert_eq!(payload.pair_token, pair);
        assert_eq!(payload.mint_node_id, None);
    }

    #[test]
    fn test_parse_valid_qr_with_mint() {
        let ticket = "nodeticket1example";
        let pair = "a".repeat(64);
        let mint_id = "mint_node_abc123";
        let qr = format!("ehash://connect?ticket={}&pair={}&mint={}", ticket, pair, mint_id);
        let payload = ConnectPayload::from_qr(&qr).unwrap();
        assert_eq!(payload.node_ticket, ticket);
        assert_eq!(payload.pair_token, pair);
        assert_eq!(payload.mint_node_id, Some(mint_id.to_string()));
    }

    #[test]
    fn test_parse_wrong_scheme() {
        let qr = format!("https://connect?ticket=abc&pair={}", "b".repeat(64));
        assert!(ConnectPayload::from_qr(&qr).is_err());
    }

    #[test]
    fn test_parse_missing_ticket() {
        let qr = format!("ehash://connect?pair={}", "c".repeat(64));
        assert!(ConnectPayload::from_qr(&qr).is_err());
    }

    #[test]
    fn test_roundtrip() {
        let ticket = "nodeticket1test";
        let pair = "d".repeat(64);
        let qr = ConnectPayload::to_qr_string(ticket, &pair, None);
        let parsed = ConnectPayload::from_qr(&qr).unwrap();
        assert_eq!(parsed.node_ticket, ticket);
        assert_eq!(parsed.pair_token, pair);
        assert_eq!(parsed.mint_node_id, None);
    }

    #[test]
    fn test_roundtrip_with_mint() {
        let ticket = "nodeticket1test";
        let pair = "d".repeat(64);
        let mint_id = "mint_node_xyz789";
        let qr = ConnectPayload::to_qr_string(ticket, &pair, Some(mint_id));
        let parsed = ConnectPayload::from_qr(&qr).unwrap();
        assert_eq!(parsed.node_ticket, ticket);
        assert_eq!(parsed.pair_token, pair);
        assert_eq!(parsed.mint_node_id, Some(mint_id.to_string()));
    }
}

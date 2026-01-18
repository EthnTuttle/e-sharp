//! Ehash TLV handler for processing incoming ehash pubkeys during channel setup.

use ehash_core::{EXTENSION_TYPE_EHASH, EhashPubkey, TLV_FIELD_TYPE_EHASH_PUBKEY};
use jd_client_sv2::{TlvHandler, TlvHandlerResult};
use stratum_apps::stratum_core::parsers_sv2::Tlv;
use tracing::{debug, info, warn};

use crate::pubkey_store::EhashPubkeyStore;

/// Ehash TLV handler that extracts pubkeys from channel setup messages.
///
/// This handler implements the `TlvHandler` trait from jd_client_sv2 and is
/// called during channel setup to process incoming TLVs from downstream miners.
#[derive(Debug)]
pub struct EhashTlvHandler {
    /// The pubkey store to insert extracted pubkeys into.
    store: EhashPubkeyStore,
    /// Whether to require ehash pubkey from downstream miners.
    /// If true, channels without valid ehash pubkey will be rejected.
    require_ehash: bool,
}

impl EhashTlvHandler {
    /// Creates a new EhashTlvHandler.
    ///
    /// # Arguments
    ///
    /// * `store` - The pubkey store to insert extracted pubkeys into
    /// * `require_ehash` - If true, reject channels without valid ehash pubkey
    pub fn new(store: EhashPubkeyStore, require_ehash: bool) -> Self {
        Self {
            store,
            require_ehash,
        }
    }

    /// Extracts the ehash pubkey from a list of TLVs.
    fn extract_ehash_pubkey(&self, tlvs: &[Tlv]) -> Option<EhashPubkey> {
        for tlv in tlvs {
            // Check if this is an ehash pubkey TLV
            if tlv.r#type.extension_type == EXTENSION_TYPE_EHASH
                && tlv.r#type.field_type == TLV_FIELD_TYPE_EHASH_PUBKEY
            {
                // Try to parse the pubkey from the TLV value (33 bytes)
                if tlv.value.len() != 33 {
                    warn!(
                        "Ehash pubkey TLV has invalid length: {} (expected 33)",
                        tlv.value.len()
                    );
                    continue;
                }

                let pubkey_bytes: [u8; 33] = tlv.value.as_slice().try_into().unwrap();
                match EhashPubkey::new(pubkey_bytes) {
                    Ok(pubkey) => {
                        debug!("Extracted ehash pubkey: {}", pubkey.to_bech32());
                        return Some(pubkey);
                    }
                    Err(e) => {
                        warn!("Invalid ehash pubkey in TLV: {}", e);
                    }
                }
            }
        }
        None
    }
}

impl TlvHandler for EhashTlvHandler {
    fn handle_channel_tlvs(
        &self,
        channel_id: u32,
        user_identity: &str,
        tlvs: &[Tlv],
        negotiated_extensions: &[u16],
    ) -> TlvHandlerResult {
        // Check if ehash extension was negotiated with this downstream
        let ehash_negotiated = negotiated_extensions.contains(&EXTENSION_TYPE_EHASH);

        if !ehash_negotiated {
            // Ehash not negotiated, store as channel without ehash
            info!(
                channel_id,
                user_identity, "Ehash extension not negotiated with downstream"
            );
            self.store.insert(channel_id, None);

            if self.require_ehash {
                return TlvHandlerResult::reject("ehash-extension-required");
            }
            return TlvHandlerResult::allow();
        }

        // Try to extract ehash pubkey from TLVs
        let pubkey = self.extract_ehash_pubkey(tlvs);

        match pubkey {
            Some(pk) => {
                info!(
                    channel_id,
                    user_identity,
                    pubkey = %pk.to_bech32(),
                    "Ehash pubkey received from downstream"
                );
                self.store.insert(channel_id, Some(pk));
                TlvHandlerResult::allow()
            }
            None => {
                warn!(
                    channel_id,
                    user_identity, "No ehash pubkey TLV in channel setup (ehash was negotiated)"
                );
                self.store.insert(channel_id, None);

                if self.require_ehash {
                    TlvHandlerResult::reject("ehash-pubkey-required")
                } else {
                    TlvHandlerResult::allow()
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test pubkey (generator point)
    const TEST_PUBKEY: [u8; 33] = [
        0x02, 0x79, 0xBE, 0x66, 0x7E, 0xF9, 0xDC, 0xBB, 0xAC, 0x55, 0xA0, 0x62, 0x95, 0xCE, 0x87,
        0x0B, 0x07, 0x02, 0x9B, 0xFC, 0xDB, 0x2D, 0xCE, 0x28, 0xD9, 0x59, 0xF2, 0x81, 0x5B, 0x16,
        0xF8, 0x17, 0x98,
    ];

    fn create_ehash_tlv(pubkey: &[u8; 33]) -> Tlv {
        Tlv::new(
            EXTENSION_TYPE_EHASH,
            TLV_FIELD_TYPE_EHASH_PUBKEY,
            pubkey.to_vec(),
        )
    }

    #[test]
    fn test_handler_with_valid_ehash_pubkey() {
        let store = EhashPubkeyStore::new();
        let handler = EhashTlvHandler::new(store.clone(), false);

        let tlv = create_ehash_tlv(&TEST_PUBKEY);
        let extensions = vec![EXTENSION_TYPE_EHASH];

        let result = handler.handle_channel_tlvs(1, "user1", &[tlv], &extensions);

        assert!(result.allow_channel);
        assert!(result.error_message.is_none());

        // Check pubkey was stored
        let stored = store.get(1);
        assert!(stored.is_some());
        assert!(stored.unwrap().is_some());
    }

    #[test]
    fn test_handler_ehash_not_negotiated() {
        let store = EhashPubkeyStore::new();
        let handler = EhashTlvHandler::new(store.clone(), false);

        let extensions: Vec<u16> = vec![]; // No ehash extension

        let result = handler.handle_channel_tlvs(1, "user1", &[], &extensions);

        assert!(result.allow_channel);

        // Channel should be stored as having no ehash
        let stored = store.get(1);
        assert!(stored.is_some());
        assert!(stored.unwrap().is_none());
    }

    #[test]
    fn test_handler_require_ehash_rejects_without_pubkey() {
        let store = EhashPubkeyStore::new();
        let handler = EhashTlvHandler::new(store.clone(), true); // require_ehash = true

        let extensions = vec![EXTENSION_TYPE_EHASH];

        // No TLVs provided
        let result = handler.handle_channel_tlvs(1, "user1", &[], &extensions);

        assert!(!result.allow_channel);
        assert_eq!(
            result.error_message,
            Some("ehash-pubkey-required".to_string())
        );
    }

    #[test]
    fn test_handler_require_ehash_rejects_without_negotiation() {
        let store = EhashPubkeyStore::new();
        let handler = EhashTlvHandler::new(store.clone(), true); // require_ehash = true

        let extensions: Vec<u16> = vec![]; // No ehash extension

        let result = handler.handle_channel_tlvs(1, "user1", &[], &extensions);

        assert!(!result.allow_channel);
        assert_eq!(
            result.error_message,
            Some("ehash-extension-required".to_string())
        );
    }

    #[test]
    fn test_handler_optional_ehash_allows_without_pubkey() {
        let store = EhashPubkeyStore::new();
        let handler = EhashTlvHandler::new(store.clone(), false); // require_ehash = false

        let extensions = vec![EXTENSION_TYPE_EHASH];

        // No TLVs provided but ehash not required
        let result = handler.handle_channel_tlvs(1, "user1", &[], &extensions);

        assert!(result.allow_channel);

        // Channel should be stored as having no ehash
        let stored = store.get(1);
        assert!(stored.is_some());
        assert!(stored.unwrap().is_none());
    }
}

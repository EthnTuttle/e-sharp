//! Ehash TLV provider for injecting ehash pubkey into channel setup.

use ehash_core::{
    EXTENSION_TYPE_EHASH, EhashPubkey, EhashPubkeyError, TLV_FIELD_TYPE_EHASH_PUBKEY,
    parse_hpub_from_username,
};
use translator_sv2::TlvProvider;

/// TLV provider that injects ehash pubkey into OpenExtendedMiningChannel messages.
///
/// This provider implements the `TlvProvider` trait from translator_sv2 and is
/// responsible for:
/// 1. Checking if the ehash extension was negotiated with the upstream pool
/// 2. Parsing the miner's hpub from their username (if present)
/// 3. Falling back to a default pubkey if no hpub is in the username
/// 4. Building the ehash TLV for channel setup
#[derive(Debug)]
pub struct EhashTlvProvider {
    /// Default pubkey to use when miner doesn't provide one in username
    default_pubkey: EhashPubkey,
}

impl EhashTlvProvider {
    /// Creates a new EhashTlvProvider with the given default hpub.
    ///
    /// # Arguments
    ///
    /// * `default_hpub` - Bech32-encoded hpub string (e.g., "hpub1q...")
    ///
    /// # Errors
    ///
    /// Returns an error if the default_hpub is not a valid bech32-encoded pubkey.
    pub fn new(default_hpub: &str) -> Result<Self, EhashPubkeyError> {
        let default_pubkey = EhashPubkey::from_bech32(default_hpub)?;
        tracing::info!(
            "EhashTlvProvider initialized with default pubkey: {}",
            default_pubkey.to_bech32()
        );
        Ok(Self { default_pubkey })
    }

    /// Returns a reference to the default pubkey.
    pub fn default_pubkey(&self) -> &EhashPubkey {
        &self.default_pubkey
    }
}

impl TlvProvider for EhashTlvProvider {
    fn get_channel_tlvs(
        &self,
        user_identity: &str,
        negotiated_extensions: &[u16],
    ) -> Vec<stratum_apps::stratum_core::parsers_sv2::Tlv> {
        use stratum_apps::stratum_core::parsers_sv2::Tlv;

        // Only inject TLV if ehash extension was negotiated
        if !negotiated_extensions.contains(&EXTENSION_TYPE_EHASH) {
            tracing::debug!(
                "Ehash extension (0x{:04x}) not negotiated, skipping TLV injection",
                EXTENSION_TYPE_EHASH
            );
            return vec![];
        }

        // Try to parse hpub from username, fall back to default
        let pubkey = match parse_hpub_from_username(user_identity) {
            Some(pk) => {
                tracing::info!(
                    "Parsed ehash pubkey from username '{}': {}",
                    user_identity,
                    pk.to_bech32()
                );
                pk
            }
            None => {
                tracing::debug!(
                    "No hpub in username '{}', using default pubkey",
                    user_identity
                );
                self.default_pubkey.clone()
            }
        };

        // Build the TLV using the constructor
        let tlv = Tlv::new(
            EXTENSION_TYPE_EHASH,
            TLV_FIELD_TYPE_EHASH_PUBKEY,
            pubkey.as_bytes().to_vec(),
        );

        tracing::debug!(
            "Built ehash TLV: extension=0x{:04x}, field=0x{:02x}, pubkey={}",
            EXTENSION_TYPE_EHASH,
            TLV_FIELD_TYPE_EHASH_PUBKEY,
            pubkey.to_bech32()
        );

        vec![tlv]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test pubkey with 0x02 prefix
    const VALID_PUBKEY_02: [u8; 33] = [
        0x02, 0x79, 0xBE, 0x66, 0x7E, 0xF9, 0xDC, 0xBB, 0xAC, 0x55, 0xA0, 0x62, 0x95, 0xCE, 0x87,
        0x0B, 0x07, 0x02, 0x9B, 0xFC, 0xDB, 0x2D, 0xCE, 0x28, 0xD9, 0x59, 0xF2, 0x81, 0x5B, 0x16,
        0xF8, 0x17, 0x98,
    ];

    fn get_test_hpub() -> String {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_02).unwrap();
        pubkey.to_bech32()
    }

    #[test]
    fn test_provider_creation() {
        let hpub = get_test_hpub();
        let provider = EhashTlvProvider::new(&hpub).unwrap();
        assert_eq!(provider.default_pubkey().as_bytes(), &VALID_PUBKEY_02);
    }

    #[test]
    fn test_provider_invalid_hpub() {
        let result = EhashTlvProvider::new("invalid");
        assert!(result.is_err());
    }

    #[test]
    fn test_no_tlv_when_extension_not_negotiated() {
        let hpub = get_test_hpub();
        let provider = EhashTlvProvider::new(&hpub).unwrap();

        // No extensions negotiated
        let tlvs = provider.get_channel_tlvs("miner1", &[]);
        assert!(tlvs.is_empty());

        // Other extensions negotiated, but not ehash
        let tlvs = provider.get_channel_tlvs("miner1", &[0x0001, 0x0002]);
        assert!(tlvs.is_empty());
    }

    #[test]
    fn test_default_pubkey_when_no_hpub_in_username() {
        let hpub = get_test_hpub();
        let provider = EhashTlvProvider::new(&hpub).unwrap();

        // Ehash extension negotiated
        let tlvs = provider.get_channel_tlvs("miner1", &[EXTENSION_TYPE_EHASH]);
        assert_eq!(tlvs.len(), 1);

        let tlv = &tlvs[0];
        assert_eq!(tlv.r#type.extension_type, EXTENSION_TYPE_EHASH);
        assert_eq!(tlv.r#type.field_type, TLV_FIELD_TYPE_EHASH_PUBKEY);
        assert_eq!(tlv.value, VALID_PUBKEY_02);
    }

    #[test]
    fn test_uses_hpub_from_username() {
        // Create provider with a different default pubkey
        let default_pubkey = [0x03u8; 33].to_vec();
        let mut default_bytes = [0u8; 33];
        default_bytes[0] = 0x03;
        for i in 1..33 {
            default_bytes[i] = 0x03;
        }
        let default_pk = EhashPubkey::new(default_bytes).unwrap();
        let default_hpub = default_pk.to_bech32();

        let provider = EhashTlvProvider::new(&default_hpub).unwrap();

        // Use the test hpub in the username
        let user_hpub = get_test_hpub();
        let username = format!("{}.worker1", user_hpub);

        let tlvs = provider.get_channel_tlvs(&username, &[EXTENSION_TYPE_EHASH]);
        assert_eq!(tlvs.len(), 1);

        // Should use the hpub from username, not default
        let tlv = &tlvs[0];
        assert_eq!(tlv.value, VALID_PUBKEY_02);
    }
}

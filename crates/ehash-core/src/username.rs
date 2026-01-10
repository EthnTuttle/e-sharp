//! Username parsing utilities for extracting ehash pubkeys.
//!
//! Miners can include their ehash pubkey in the SV2 username field using
//! the bech32 "hpub" format. This module provides utilities to extract
//! the pubkey from various username formats.
//!
//! Supported formats:
//! - `"hpub1q..."` - Just the pubkey
//! - `"hpub1q....worker1"` - Pubkey with worker suffix after first dot

use crate::bech32::HPUB_HRP;
use crate::pubkey::EhashPubkey;

/// Parses an ehash pubkey from a mining username.
///
/// Supports formats:
/// - `"hpub1q..."` - Just the pubkey (entire string is bech32)
/// - `"hpub1q....worker1"` - Pubkey with worker suffix (split on first dot after data)
///
/// # Returns
///
/// Returns `Some(EhashPubkey)` if a valid hpub is found, `None` otherwise.
///
/// # Examples
///
/// ```ignore
/// // Full pubkey as username
/// let pubkey = parse_hpub_from_username("hpub1qy79be66...").unwrap();
///
/// // Pubkey with worker suffix
/// let pubkey = parse_hpub_from_username("hpub1qy79be66....worker1").unwrap();
///
/// // No hpub prefix
/// assert!(parse_hpub_from_username("worker1").is_none());
/// ```
pub fn parse_hpub_from_username(username: &str) -> Option<EhashPubkey> {
    // Must start with "hpub" prefix
    if !username.to_lowercase().starts_with(HPUB_HRP) {
        return None;
    }

    // Try to find the separator (first dot after the bech32 '1' separator)
    // bech32 format: hrp + "1" + data
    // So we look for a dot that comes after the "1"
    if let Some(one_pos) = username.find('1') {
        // Look for a dot after the bech32 data
        // The data portion is everything after the '1' until we hit a dot (if any)
        let data_start = one_pos + 1;
        if let Some(dot_pos) = username[data_start..].find('.') {
            // There's a worker suffix - extract just the hpub part
            let hpub_part = &username[..data_start + dot_pos];
            return EhashPubkey::from_bech32(hpub_part).ok();
        }
    }

    // No dot found - try parsing the entire string as bech32
    EhashPubkey::from_bech32(username).ok()
}

/// Extracts the worker suffix from a username if present.
///
/// # Returns
///
/// Returns `Some(&str)` with the worker suffix if the username contains
/// an hpub followed by a dot and suffix, `None` otherwise.
///
/// # Examples
///
/// ```ignore
/// assert_eq!(extract_worker_suffix("hpub1q....worker1"), Some("worker1"));
/// assert_eq!(extract_worker_suffix("hpub1q..."), None);
/// assert_eq!(extract_worker_suffix("worker1"), None);
/// ```
pub fn extract_worker_suffix(username: &str) -> Option<&str> {
    // Must start with "hpub" prefix
    if !username.to_lowercase().starts_with(HPUB_HRP) {
        return None;
    }

    // Find the '1' separator in bech32
    if let Some(one_pos) = username.find('1') {
        let data_start = one_pos + 1;
        // Find the first dot after the bech32 data
        if let Some(dot_pos) = username[data_start..].find('.') {
            let suffix_start = data_start + dot_pos + 1;
            if suffix_start < username.len() {
                return Some(&username[suffix_start..]);
            }
        }
    }

    None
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
    fn test_parse_hpub_only() {
        let hpub = get_test_hpub();
        let pubkey = parse_hpub_from_username(&hpub).unwrap();
        assert_eq!(pubkey.as_bytes(), &VALID_PUBKEY_02);
    }

    #[test]
    fn test_parse_hpub_with_worker_suffix() {
        let hpub = get_test_hpub();
        let username = format!("{}.worker1", hpub);
        let pubkey = parse_hpub_from_username(&username).unwrap();
        assert_eq!(pubkey.as_bytes(), &VALID_PUBKEY_02);
    }

    #[test]
    fn test_parse_hpub_with_multi_part_suffix() {
        let hpub = get_test_hpub();
        let username = format!("{}.rig1.gpu0", hpub);
        let pubkey = parse_hpub_from_username(&username).unwrap();
        assert_eq!(pubkey.as_bytes(), &VALID_PUBKEY_02);
    }

    #[test]
    fn test_parse_no_hpub_prefix() {
        assert!(parse_hpub_from_username("worker1").is_none());
        assert!(parse_hpub_from_username("alice.worker1").is_none());
        assert!(parse_hpub_from_username("").is_none());
    }

    #[test]
    fn test_parse_invalid_hpub() {
        // Invalid bech32 with hpub prefix
        assert!(parse_hpub_from_username("hpub1invalid").is_none());
    }

    #[test]
    fn test_parse_case_insensitive() {
        let hpub = get_test_hpub().to_uppercase();
        let pubkey = parse_hpub_from_username(&hpub).unwrap();
        assert_eq!(pubkey.as_bytes(), &VALID_PUBKEY_02);
    }

    #[test]
    fn test_extract_worker_suffix() {
        let hpub = get_test_hpub();

        // No suffix
        assert_eq!(extract_worker_suffix(&hpub), None);

        // Single suffix
        let username = format!("{}.worker1", hpub);
        assert_eq!(extract_worker_suffix(&username), Some("worker1"));

        // Multi-part suffix (returns everything after first dot)
        let username = format!("{}.rig1.gpu0", hpub);
        assert_eq!(extract_worker_suffix(&username), Some("rig1.gpu0"));
    }

    #[test]
    fn test_extract_suffix_no_hpub() {
        assert_eq!(extract_worker_suffix("worker1"), None);
        assert_eq!(extract_worker_suffix("alice.worker1"), None);
    }

    #[test]
    fn test_extract_suffix_empty_suffix() {
        let hpub = get_test_hpub();
        // Trailing dot with no suffix
        let username = format!("{}.", hpub);
        assert_eq!(extract_worker_suffix(&username), None);
    }
}

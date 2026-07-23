//! QR code / pairing URI payload generation for mobile pairing.
//!
//! Token generation is owned by [`ehash_iroh::admission::AdmissionPolicy`]
//! (the single source of truth the Iroh accept loop validates against). This
//! module only formats an already-minted token into the pairing URI the phone
//! scans.

/// Build a pairing URI from the daemon's Iroh NodeId (ticket) and a pair token.
///
/// The daemon renders this as a QR code; the phone scans it to connect.
/// Format: `ehash://connect?ticket=<node_id>&pair=<token>`
///
/// The `pair_token` MUST be one produced by
/// `AdmissionPolicy::generate_pair_token` so that the accept loop's `pair`
/// handler will accept it.
pub fn build_pairing_uri(node_id: &str, pair_token: &str) -> String {
    format!("ehash://connect?ticket={}&pair={}", node_id, pair_token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_pairing_uri() {
        let uri = build_pairing_uri("nodeticket1example", "deadbeef");
        assert_eq!(
            uri,
            "ehash://connect?ticket=nodeticket1example&pair=deadbeef"
        );
    }
}

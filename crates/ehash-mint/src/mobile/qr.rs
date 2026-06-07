//! QR code payload generation for mobile pairing.

use crate::mobile::pairing::PairingState;

/// Generate a QR code payload string for mobile pairing.
///
/// The daemon displays this as a QR code. The phone scans it to connect.
/// Format: ehash://connect?ticket=<node_ticket>&pair=<token>
pub fn generate_pairing_qr(
    node_ticket: &str,
    pairing_state: &mut PairingState,
) -> String {
    let pair_token = pairing_state.generate_token();
    format!("ehash://connect?ticket={}&pair={}", node_ticket, pair_token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_pairing_qr() {
        let mut state = PairingState::new();
        let qr = generate_pairing_qr("nodeticket1example", &mut state);
        assert!(qr.starts_with("ehash://connect?ticket=nodeticket1example&pair="));
        // Pair token should be 64 hex chars
        let pair = qr.split("pair=").nth(1).unwrap();
        assert_eq!(pair.len(), 64);
    }
}

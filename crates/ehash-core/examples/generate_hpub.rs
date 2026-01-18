//! Generate valid hpub strings for testing.
//!
//! Run with: cargo run -p ehash-core --example generate_hpub

use ehash_core::EhashPubkey;

fn main() {
    // The secp256k1 generator point G (compressed, 02 prefix)
    let generator_point: [u8; 33] = [
        0x02, 0x79, 0xBE, 0x66, 0x7E, 0xF9, 0xDC, 0xBB, 0xAC, 0x55, 0xA0, 0x62, 0x95, 0xCE, 0x87,
        0x0B, 0x07, 0x02, 0x9B, 0xFC, 0xDB, 0x2D, 0xCE, 0x28, 0xD9, 0x59, 0xF2, 0x81, 0x5B, 0x16,
        0xF8, 0x17, 0x98,
    ];

    let pubkey = EhashPubkey::new(generator_point).expect("valid pubkey");
    let hpub = pubkey.to_bech32();

    println!("Generator Point G (hpub):");
    println!("  {}", hpub);
    println!();

    // Verify roundtrip
    let decoded = EhashPubkey::from_bech32(&hpub).expect("valid bech32");
    assert_eq!(pubkey, decoded);
    println!("Roundtrip verification: OK");
    println!();

    // Generate a few more test pubkeys with different prefixes
    let test_pubkey_03: [u8; 33] = [
        0x03, 0x79, 0xBE, 0x66, 0x7E, 0xF9, 0xDC, 0xBB, 0xAC, 0x55, 0xA0, 0x62, 0x95, 0xCE, 0x87,
        0x0B, 0x07, 0x02, 0x9B, 0xFC, 0xDB, 0x2D, 0xCE, 0x28, 0xD9, 0x59, 0xF2, 0x81, 0x5B, 0x16,
        0xF8, 0x17, 0x98,
    ];

    let pubkey_03 = EhashPubkey::new(test_pubkey_03).expect("valid pubkey");
    println!("Test pubkey (03 prefix):");
    println!("  {}", pubkey_03.to_bech32());
}

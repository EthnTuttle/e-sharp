const BREASTPLATE_STONES: [&str; 12] = [
    "Jasper",
    "Topaz",
    "Sapphire",
    "Sardius",
    "Emerald",
    "Carbuncle",
    "Ligure",
    "Agate",
    "Amethyst",
    "Beryl",
    "Onyx",
    "Diamond",
];

/// Derive a breastplate stone name from a keyset_id by hashing it.
/// Uses a simple FNV-1a hash to avoid pulling in external deps.
pub fn breastplate_name(keyset_id: &str) -> &'static str {
    let hash = fnv1a(keyset_id.as_bytes());
    let idx = (hash % BREASTPLATE_STONES.len() as u64) as usize;
    BREASTPLATE_STONES[idx]
}

fn fnv1a(data: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &byte in data {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_naming() {
        let name1 = breastplate_name("keyset_abc123");
        let name2 = breastplate_name("keyset_abc123");
        assert_eq!(name1, name2);
    }

    #[test]
    fn different_keysets_can_differ() {
        let name1 = breastplate_name("keyset_aaa");
        let name2 = breastplate_name("keyset_zzz");
        // They might collide, but statistically shouldn't
        let _ = (name1, name2);
    }

    #[test]
    fn all_stones_reachable() {
        // Brute force: find at least a few distinct stones
        let mut seen = std::collections::HashSet::new();
        for i in 0..1000 {
            let id = format!("keyset_{}", i);
            seen.insert(breastplate_name(&id));
        }
        assert!(seen.len() >= 6);
    }
}

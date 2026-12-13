//! The versions of the game data file that pocketale is tested on. The
//! shrinker identifies its input by the SHA-256 hash of the data file.

/// (hash as lower-case hex, description of the version).
pub const KNOWN: &[(&str, &str)] = &[(
    "2ed3777256ef83e03069da8317a7cf8ea297f9291e751b4f160257cfae438f4e",
    "GOG, macOS, game.ios",
)];

/// The description of a known version, or `None` for a hash that pocketale
/// does not know.
pub fn known(hash: &[u8; 32]) -> Option<&'static str> {
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    KNOWN.iter().find(|(h, _)| *h == hex).map(|(_, d)| *d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_hash_is_known_and_another_is_not() {
        let mut h = [0u8; 32];
        for (i, pair) in KNOWN[0].0.as_bytes().chunks(2).enumerate() {
            h[i] = u8::from_str_radix(std::str::from_utf8(pair).unwrap_or("00"), 16).unwrap_or(0);
        }
        assert_eq!(known(&h), Some(KNOWN[0].1));
        h[0] ^= 1;
        assert_eq!(known(&h), None);
    }

    #[test]
    fn each_listed_hash_is_64_hex_digits() {
        for (h, _) in KNOWN {
            assert_eq!(h.len(), 64);
            assert!(
                h.chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            );
        }
    }
}

//! Local-only generation and conservative advisory strength checks.
use crate::error::{Result, VaultError};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

const UPPER: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const LOWER: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
const DIGITS: &[u8] = b"0123456789";
const SYMBOLS: &[u8] = b"!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";
// The exact exclusion set is part of the user-visible generator contract.
const AMBIGUOUS: &[u8] = b"Il1O0o|`'\"\\{}[]()";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct GeneratorOptions {
    pub length: usize,
    pub uppercase: bool,
    pub lowercase: bool,
    pub digits: bool,
    pub symbols: bool,
    pub exclude_ambiguous: bool,
}
impl Default for GeneratorOptions {
    fn default() -> Self {
        Self {
            length: 12,
            uppercase: true,
            lowercase: true,
            digits: true,
            symbols: true,
            exclude_ambiguous: false,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PasswordStrength {
    /// A local heuristic from 0 (very weak) to 4 (stronger). Not a breach lookup.
    pub score: u8,
    pub label: String,
    pub warnings: Vec<String>,
}

struct RandomBytes {
    bytes: Zeroizing<[u8; 256]>,
    cursor: usize,
}
impl RandomBytes {
    fn new() -> Self {
        Self {
            bytes: Zeroizing::new([0; 256]),
            cursor: 256,
        }
    }
    fn byte(&mut self) -> Result<u8> {
        if self.cursor == self.bytes.len() {
            getrandom::getrandom(&mut *self.bytes).map_err(|_| {
                VaultError::new("RANDOM_FAILED", "Secure system randomness is unavailable.")
            })?;
            self.cursor = 0;
        }
        let byte = self.bytes[self.cursor];
        self.bytes[self.cursor] = 0;
        self.cursor += 1;
        Ok(byte)
    }
    fn index(&mut self, count: usize) -> Result<usize> {
        debug_assert!((1..=256).contains(&count));
        let cutoff = 256 - (256 % count);
        loop {
            let byte = usize::from(self.byte()?);
            if byte < cutoff {
                return Ok(byte % count);
            }
        }
    }
}

pub fn generate(options: &GeneratorOptions) -> Result<Zeroizing<String>> {
    if !(8..=128).contains(&options.length) {
        return Err(VaultError::new(
            "GENERATOR_OPTIONS",
            "Password length must be between 8 and 128.",
        ));
    }
    let enabled = [
        options.uppercase,
        options.lowercase,
        options.digits,
        options.symbols,
    ];
    let required = enabled
        .iter()
        .enumerate()
        .fold(0u8, |mask, (i, on)| mask | if *on { 1 << i } else { 0 });
    if required == 0 {
        return Err(VaultError::new(
            "GENERATOR_OPTIONS",
            "Select at least one character class.",
        ));
    }
    // Alphabet and class labels are public, fixed-size scratch, never secrets.
    let mut alphabet = [0u8; 94];
    let mut classes = [0u8; 94];
    let mut alphabet_len = 0;
    for (class, chars) in [UPPER, LOWER, DIGITS, SYMBOLS].iter().enumerate() {
        if !enabled[class] {
            continue;
        }
        for &ch in *chars {
            if options.exclude_ambiguous && AMBIGUOUS.contains(&ch) {
                continue;
            }
            alphabet[alphabet_len] = ch;
            classes[alphabet_len] = 1 << class;
            alphabet_len += 1;
        }
    }
    let mut random = RandomBytes::new();
    let mut candidate = Zeroizing::new([0u8; 128]);
    // Generate uniformly from the union and reject entire candidates lacking a
    // selected class. This is uniform conditioned on class coverage, without a
    // biased modulo selection, forced-character distribution, or shuffle.
    for _ in 0..1024 {
        let mut seen = 0;
        for byte in candidate[..options.length].iter_mut() {
            let index = random.index(alphabet_len)?;
            *byte = alphabet[index];
            seen |= classes[index];
        }
        if seen == required {
            let mut out = Zeroizing::new(String::new());
            out.try_reserve_exact(options.length).map_err(|_| {
                VaultError::new(
                    "ALLOCATION_FAILED",
                    "Not enough memory to generate a password.",
                )
            })?;
            for byte in &candidate[..options.length] {
                out.push(char::from(*byte));
            }
            return Ok(out);
        }
    }
    Err(VaultError::new(
        "RANDOM_FAILED",
        "A password could not be generated. Try again.",
    ))
}

/// Advice only: deliberately no crack-time/entropy claims or network requests.
/// Checks short length, common terms, repetition, and obvious ASCII sequences.
pub fn assess_strength(password: &str) -> PasswordStrength {
    let length = password.chars().count();
    let mut warnings = Vec::new();
    if length < 12 {
        warnings.push("Use at least 12 characters.".to_owned());
    }
    const COMMON: &[&str] = &[
        "password", "passw0rd", "qwerty", "letmein", "welcome", "admin", "iloveyou", "123456",
        "abc123",
    ];
    let common = COMMON.iter().any(|term| {
        password
            .as_bytes()
            .windows(term.len())
            .any(|window| window.eq_ignore_ascii_case(term.as_bytes()))
    });
    if common {
        warnings.push("Avoid common passwords and predictable words.".to_owned());
    }
    let mut chars = password.chars();
    let first = chars.next();
    let repeated = first.is_some() && chars.all(|ch| Some(ch) == first);
    let mut periodic = false;
    for period in 1..=4 {
        if password.len() >= period * 3
            && password
                .as_bytes()
                .iter()
                .enumerate()
                .all(|(i, b)| *b == password.as_bytes()[i % period])
        {
            periodic = true;
            break;
        }
    }
    if repeated || periodic {
        warnings.push("Avoid repeating characters or short patterns.".to_owned());
    }
    let sequential = password.as_bytes().windows(6).any(|run| {
        run.windows(2).all(|pair| {
            pair[0].to_ascii_lowercase().checked_add(1) == Some(pair[1].to_ascii_lowercase())
        }) || run.windows(2).all(|pair| {
            pair[1].to_ascii_lowercase().checked_add(1) == Some(pair[0].to_ascii_lowercase())
        })
    });
    if sequential {
        warnings.push("Avoid predictable character sequences.".to_owned());
    }
    let mut score = match length {
        0..=7 => 0,
        8..=11 => 1,
        12..=15 => 2,
        16..=23 => 3,
        _ => 4,
    };
    if common || repeated || periodic || sequential {
        score = score.min(1);
    }
    // Length is useful for passphrases; punctuation is not mandatory.
    let label = ["Very weak", "Weak", "Fair", "Good", "Stronger"][score as usize].to_owned();
    PasswordStrength {
        score,
        label,
        warnings,
    }
}

pub fn is_weak(password: &str) -> bool {
    assess_strength(password).score < 3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_class_combination_and_length_boundaries() {
        for mask in 1u8..16 {
            for length in [8, 24, 128] {
                for exclude in [false, true] {
                    let options = GeneratorOptions {
                        length,
                        uppercase: mask & 1 != 0,
                        lowercase: mask & 2 != 0,
                        digits: mask & 4 != 0,
                        symbols: mask & 8 != 0,
                        exclude_ambiguous: exclude,
                    };
                    let password = generate(&options).unwrap();
                    assert_eq!(password.len(), length);
                    for (bit, class) in [UPPER, LOWER, DIGITS, SYMBOLS].iter().enumerate() {
                        let present = password.bytes().any(|b| class.contains(&b));
                        assert_eq!(present, mask & (1 << bit) != 0);
                    }
                    if exclude {
                        assert!(password.bytes().all(|b| !AMBIGUOUS.contains(&b)));
                    }
                }
            }
        }
    }
    #[test]
    fn invalid_options_and_safe_serde_defaults() {
        for length in [0, 7, 129, usize::MAX] {
            assert_eq!(
                generate(&GeneratorOptions {
                    length,
                    ..Default::default()
                })
                .unwrap_err()
                .code,
                "GENERATOR_OPTIONS"
            );
        }
        assert!(generate(&GeneratorOptions {
            uppercase: false,
            lowercase: false,
            digits: false,
            symbols: false,
            ..Default::default()
        })
        .is_err());
        let default: GeneratorOptions = serde_json::from_str("{}").unwrap();
        assert_eq!(default.length, 12);
        assert!(default.uppercase && default.lowercase && default.digits && default.symbols);
        assert!(
            serde_json::from_str::<GeneratorOptions>(r#"{"excludeAmbiguous":true}"#)
                .unwrap()
                .exclude_ambiguous
        );
        assert!(serde_json::from_str::<GeneratorOptions>(r#"{"length":-1}"#).is_err());
        assert!(serde_json::from_str::<GeneratorOptions>(r#"{"surprise":true}"#).is_err());
    }
    #[test]
    fn entropy_index_rejects_modulo_tail() {
        let mut random = RandomBytes {
            bytes: Zeroizing::new([0; 256]),
            cursor: 0,
        };
        // With 94 choices, 188..255 must be rejected rather than reduced modulo 94.
        random.bytes[..4].copy_from_slice(&[255, 188, 187, 94]);
        assert_eq!(random.index(94).unwrap(), 93);
        assert_eq!(random.cursor, 3);
        assert_eq!(random.index(94).unwrap(), 0);
        assert_eq!(random.cursor, 4);
    }
    #[test]
    fn strength_is_local_conservative_and_unicode_safe() {
        for password in [
            "",
            "short",
            "password123456789",
            "aaaaaaaaaaaaaaaaaaaaaaaa",
            "abcabcabcabcabcabc",
            "987654321000000000",
        ] {
            assert!(is_weak(password), "fictional weak case");
        }
        assert_eq!(assess_strength("秘密").score, 0);
        assert!(assess_strength("fictional river comet lantern orbit").score >= 3);
        let text = serde_json::to_string(&assess_strength("do-not-leak-this-fixture")).unwrap();
        assert!(!text.contains("do-not-leak-this-fixture"));
    }
    #[test]
    fn fresh_generation_is_not_deterministic() {
        let options = GeneratorOptions::default();
        assert_ne!(generate(&options).unwrap(), generate(&options).unwrap());
    }
}

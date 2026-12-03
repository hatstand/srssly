use std::fmt;

use bip39::Mnemonic;
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::{Zeroize, Zeroizing};

use crate::keys::looks_random;
use crate::passkey::PrfOutput;
use crate::{Error, Result, random_bytes};

/// A random 32-byte secret, written as 24 BIP39 English words, for recovery
/// when every passkey is gone. It is not the root secret: the root is sealed
/// to it like to one more passkey, so it keeps working across rotations.
/// Reading the words needs the `show-recovery-key` feature; the phrase is
/// wiped on drop.
pub struct RecoveryKey(Mnemonic);

impl RecoveryKey {
    /// A new random recovery key. Register it with
    /// [`AccountKeys::set_recovery_key`](crate::AccountKeys::set_recovery_key),
    /// which calls this.
    pub(crate) fn generate() -> Self {
        let mut bytes = Zeroizing::new(random_bytes::<32>());
        while !looks_random(&bytes) {
            *bytes = random_bytes();
        }
        Self(Mnemonic::from_entropy(bytes.as_ref()).expect("32 bytes is valid BIP39 entropy"))
    }

    /// Parses words separated by whitespace, ignoring case and extra spaces.
    /// Rejects phrases whose secret is obviously not random, such as
    /// "abandon abandon ... art".
    pub fn parse(words: &str) -> Result<Self> {
        // Any Unicode whitespace separates words (a pasted phrase can carry
        // non-breaking spaces), but BIP39 English words are ASCII. Refusing
        // other words means lowercasing can't lengthen one, so the buffer
        // sized up front never reallocates and leaves no stray copy.
        let mut normalized = Zeroizing::new(String::with_capacity(words.len()));
        for word in words.split_whitespace() {
            if !word.is_ascii() {
                return Err(Error::InvalidRecoveryKey(
                    "not an English BIP39 phrase".into(),
                ));
            }
            if !normalized.is_empty() {
                normalized.push(' ');
            }
            normalized.extend(word.chars().map(|c| c.to_ascii_lowercase()));
        }
        let m = Mnemonic::parse(normalized.as_str())
            .map_err(|e| Error::InvalidRecoveryKey(e.to_string()))?;
        if m.word_count() != 24 {
            return Err(Error::InvalidRecoveryKey(format!(
                "expected 24 words, got {}",
                m.word_count()
            )));
        }
        if !looks_random(&entropy(&m)) {
            return Err(Error::InvalidRecoveryKey("not a random key".into()));
        }
        Ok(Self(m))
    }

    /// What the recovery key stands in for a passkey's PRF output:
    /// `HKDF-SHA256(salt = "srssly/v4/recovery-key", ikm = the 32 bytes,
    /// info = "prf")`. The sealing key pair and binding MAC derive from it
    /// exactly as from a passkey's.
    pub(crate) fn prf(&self) -> PrfOutput {
        let mut out = Zeroizing::new([0u8; 32]);
        Hkdf::<Sha256>::new(Some(b"srssly/v4/recovery-key"), entropy(&self.0).as_ref())
            .expand(b"prf", out.as_mut())
            .expect("HKDF output length is valid");
        PrfOutput::from_bytes(&mut out).expect("HKDF output looks random")
    }

    /// Where a relay finds the account for this key, so a user with only the
    /// recovery key can sign in: `HKDF-SHA256(salt = "srssly/v4/recovery-key",
    /// ikm = the 32 bytes, info = "lookup")`. Public, and stored in the
    /// recovery slot; it reveals nothing about the PRF stand-in.
    pub fn lookup_id(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        Hkdf::<Sha256>::new(Some(b"srssly/v4/recovery-key"), entropy(&self.0).as_ref())
            .expand(b"lookup", &mut out)
            .expect("HKDF output length is valid");
        out
    }

    /// The 24 words, to show the user once. Only built with
    /// `show-recovery-key`, since they unlock the root secret.
    #[cfg(any(test, feature = "show-recovery-key"))]
    pub fn words(&self) -> Zeroizing<String> {
        Zeroizing::new(self.0.to_string())
    }
}

/// The 32 bytes a 24-word phrase encodes.
fn entropy(m: &Mnemonic) -> Zeroizing<[u8; 32]> {
    let (mut entropy, len) = m.to_entropy_array();
    debug_assert_eq!(len, 32);
    let mut bytes = Zeroizing::new([0u8; 32]);
    bytes.copy_from_slice(&entropy[..32]);
    entropy.zeroize();
    bytes
}

impl fmt::Debug for RecoveryKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecoveryKey(..)")
    }
}

#[cfg(test)]
impl RecoveryKey {
    /// A recovery key with chosen bytes, for known answers.
    pub(crate) fn from_entropy(bytes: &[u8; 32]) -> Self {
        Self(Mnemonic::from_entropy(bytes).unwrap())
    }

    pub(crate) fn same_as(&self, other: &Self) -> bool {
        *entropy(&self.0) == *entropy(&other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::tests::assert_hex;

    #[test]
    fn round_trip() {
        let key = RecoveryKey::generate();
        assert_eq!(key.words().split(' ').count(), 24);
        assert!(
            RecoveryKey::parse(key.words().as_str())
                .unwrap()
                .same_as(&key)
        );
        assert!(!RecoveryKey::generate().same_as(&key));
    }

    #[test]
    fn parsing_is_forgiving_about_case_and_spacing() {
        let key = RecoveryKey::generate();
        let words = key.words().to_uppercase().replace(' ', " \u{00a0}\n");
        assert!(RecoveryKey::parse(&words).unwrap().same_as(&key));
    }

    #[test]
    fn rejects_bad_checksum_and_short_keys() {
        let words = RecoveryKey::generate().words();
        let mut list: Vec<&str> = words.split(' ').collect();
        // Any other last word keeps a valid checksum 1 time in 256, so pick
        // one BIP39 itself says has a bad checksum.
        let last = list[23];
        list[23] = bip39::Language::English
            .word_list()
            .iter()
            .copied()
            .find(|w| {
                let mut l = list.clone();
                l[23] = w;
                *w != last
                    && matches!(
                        Mnemonic::parse(l.join(" ")),
                        Err(bip39::Error::InvalidChecksum)
                    )
            })
            .unwrap();
        assert!(RecoveryKey::parse(&list.join(" ")).is_err());
        let twelve = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
        assert!(matches!(
            RecoveryKey::parse(twelve),
            Err(Error::InvalidRecoveryKey(_))
        ));
    }

    #[test]
    fn rejects_non_ascii_phrases() {
        let words = RecoveryKey::generate().words();
        let fancy = words.replacen('a', "\u{0130}", 1);
        assert!(matches!(
            RecoveryKey::parse(&fancy),
            Err(Error::InvalidRecoveryKey(_))
        ));
    }

    #[test]
    fn rejects_non_random_phrases() {
        // Valid BIP39 for 32 zero bytes, but not a key anyone generated.
        let zeros = format!("{}art", "abandon ".repeat(23));
        assert!(matches!(
            RecoveryKey::parse(&zeros),
            Err(Error::InvalidRecoveryKey(_))
        ));
    }

    #[test]
    fn known_vector() {
        // A BIP39 test vector from the reference implementation.
        let bytes = [
            0x68, 0xa7, 0x9e, 0xac, 0xa2, 0x32, 0x48, 0x73, 0xea, 0xcc, 0x50, 0xcb, 0x9c, 0x6e,
            0xca, 0x8c, 0xc6, 0x8e, 0xa5, 0xd9, 0x36, 0xf9, 0x87, 0x87, 0xc6, 0x0c, 0x7e, 0xbc,
            0x74, 0xe6, 0xce, 0x7c,
        ];
        let key = RecoveryKey::from_entropy(&bytes);
        assert_eq!(
            key.words().as_str(),
            "hamster diagram private dutch cause delay private meat slide toddler razor book happy fancy gospel tennis maple dilemma loan word shrug inflict delay length"
        );
    }

    /// Pins the PRF stand-in; `scripts/known_answers.py` derives the same
    /// bytes independently.
    #[test]
    fn known_prf() {
        let key = RecoveryKey::from_entropy(&std::array::from_fn(|i| 0x40 + i as u8));
        assert_hex(
            "recovery_prf",
            key.prf().as_bytes(),
            "d393d5b0bc63b4294bd9331750a9d9c65b39a105c89238e18370fbf0471cb83d",
        );
        assert_hex(
            "recovery_lookup_id",
            &key.lookup_id(),
            "48d5ea1e7e3d7070969f0418c155211db09005e971fdacf88f51213d29eb3c39",
        );
    }
}

//! Key management for Srssly's end-to-end encrypted sync.
//!
//! Every account has one random 32-byte [`RootSecret`]. It never leaves a
//! device unencrypted. The relay stores an [`AccountKeys`] record holding one
//! [`WrappedSecret`] per passkey: the root secret sealed with HPKE to an X25519
//! key pair derived from that passkey's WebAuthn PRF output. So:
//!
//! - signing in with any registered passkey unlocks the root secret,
//! - adding a passkey needs only the root secret and the new passkey's PRF output,
//! - rotating the root secret re-seals it to every stored public key without
//!   asking each passkey again.
//!
//! The data and relay-authentication keys are derived from the root secret
//! (see [`DerivedKeys`]). A [`RecoveryKey`] (24 BIP39 words) is one more
//! key the root is sealed to, for when every passkey is gone; it keeps
//! working across rotations.
//!
//! Authenticators sit behind the [`PrfAuthenticator`] trait. [`SoftPasskey`]
//! is a software stand-in for tests and the CLI; hardware keys and platform
//! passkeys plug in behind the same trait later.

mod account;
mod b64;
mod error;
mod keys;
mod passkey;
mod request;
mod transcript;

// Keep `crate::recovery` and `crate::wrap` as short paths inside the crate.
use keys::{recovery, wrap};

pub use account::{
    AccountId, AccountKeys, Binding, EpochLink, KnownEpoch, MAX_EPOCHS, MAX_LABEL_BYTES,
    MAX_PASSKEYS, MAX_RECORD_BYTES, PasskeyInfo, RecoverySlot,
};
pub use error::{Error, Result};
pub use keys::envelope::{MAX_RECORD_CONTENT, RECORD_BODY_SIZES, sealed_epoch};
pub use keys::keyring::{Keyring, MAX_OLD_DATA_KEYS};
pub use keys::record::{RecordId, RecordIdKey};
pub use keys::{
    AuthKey, AuthPublicKey, DataKey, DerivedKeys, KeyCheck, RecordPublicKey, RootSecret,
};
#[cfg(any(test, feature = "soft-passkey"))]
pub use passkey::SoftPasskey;
pub use passkey::{
    CredentialIdHash, PRF_INPUT, PasskeyKeyPair, PrfAuthenticator, PrfOutput, ctap_hmac_secret_salt,
};
pub use recovery::RecoveryKey;
pub use request::RelayRequest;
pub use wrap::WrappedSecret;
/// Format version of every serialized structure in this crate.
pub const FORMAT_VERSION: u32 = 4;

pub(crate) fn random_bytes<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    getrandom::fill(&mut out).expect("system random number generator failed");
    out
}

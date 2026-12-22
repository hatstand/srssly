//! The parts of srssly-keys and srssly-content that the iOS app calls,
//! exported to Swift with UniFFI. Swift sees these as the `SrsslyRust`
//! module; see `scripts/build-rust-ios.sh`.
//!
//! Keep this thin: types and logic live in srssly-keys, and secrets cross
//! the boundary only where the app must store them.
//!
//! It also carries srssly-content's per-feed logic (see `content`), since
//! an app links one Rust static library.

mod content;
mod records;
mod session;
mod sign;

pub use content::{
    ExtractedArticle, FeedItemContent, PageImage, detect_cache_mode, effective_cache_mode,
    extract_article, is_picture_post, matching_images,
};
pub use records::{RecordKeys, SealedRecord, keyring_record_id};
pub use session::{
    NewAccount, Session, create_account, prf_input, session_from_device_seal, unlock_with_passkey,
};
pub use sign::SignedHeaders;

uniffi::setup_scaffolding!();

/// Format version of the account records the Rust core reads and writes.
#[uniffi::export]
pub fn format_version() -> u32 {
    srssly_keys::FORMAT_VERSION
}

/// An error from the key core. `code` is stable (see srssly-keys' `Error::code`);
/// `message` is for logs.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum KeysError {
    #[error("{code}: {message}")]
    Failed { code: String, message: String },
}

impl KeysError {
    fn malformed(what: &str) -> Self {
        Self::Failed {
            code: "malformed".into(),
            message: format!("malformed {what}"),
        }
    }
}

impl From<srssly_keys::Error> for KeysError {
    fn from(e: srssly_keys::Error) -> Self {
        Self::Failed {
            code: e.code().into(),
            message: e.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reports_the_core_format_version() {
        assert_eq!(super::format_version(), srssly_keys::FORMAT_VERSION);
    }
}

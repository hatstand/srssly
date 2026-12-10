//! The part of srssly-keys that the web client calls, for the browser
//! through wasm-bindgen. It mirrors the iOS bindings (srssly-keys-ffi): the
//! root secret stays inside WebAssembly, and JavaScript gets account IDs,
//! signed headers and sealed records.

mod records;
mod session;

pub use records::{RecordKeys, SealedRecord, keyring_record_id};
pub use session::{
    Session, SignedHeaders, prf_input, session_from_device_seal, unlock_with_passkey,
};

use wasm_bindgen::prelude::*;

/// An error from the key core, thrown to JavaScript. `code` is stable (see
/// srssly-keys' `Error::code`); `message` is for logs.
#[wasm_bindgen]
#[derive(Debug)]
pub struct KeysError {
    code: String,
    message: String,
}

#[wasm_bindgen]
impl KeysError {
    #[wasm_bindgen(getter)]
    pub fn code(&self) -> String {
        self.code.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn message(&self) -> String {
        self.message.clone()
    }
}

impl KeysError {
    fn malformed(what: &str) -> Self {
        Self {
            code: "malformed".into(),
            message: format!("malformed {what}"),
        }
    }
}

impl From<srssly_keys::Error> for KeysError {
    fn from(e: srssly_keys::Error) -> Self {
        Self {
            code: e.code().into(),
            message: e.to_string(),
        }
    }
}

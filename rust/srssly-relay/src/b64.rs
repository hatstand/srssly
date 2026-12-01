//! Binary values in JSON bodies: unpadded base64url strings.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Bytes as base64url; with `N` > 0, exactly `N` of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct B64Bytes<const N: usize = 0>(pub Vec<u8>);

impl<const N: usize> Serialize for B64Bytes<N> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&B64.encode(&self.0))
    }
}

impl<'de, const N: usize> Deserialize<'de> for B64Bytes<N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        let bytes = B64.decode(s).map_err(D::Error::custom)?;
        if N > 0 && bytes.len() != N {
            return Err(D::Error::custom(format!("expected {N} bytes")));
        }
        Ok(Self(bytes))
    }
}

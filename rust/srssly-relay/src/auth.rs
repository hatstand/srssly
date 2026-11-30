//! Request signatures, as "Signed requests" in `docs/sync-protocol.md`
//! specifies.

use std::collections::{HashSet, VecDeque};

/// How long a nonce is remembered, in seconds: longer than the whole window.
const NONCE_TTL: u64 = 120;

/// The `(account, nonce)` pairs seen in the last [`NONCE_TTL`] seconds. In
/// memory only: a restart forgets them, which the protocol allows for.
#[derive(Default)]
pub struct NonceCache {
    seen: HashSet<AccountNonce>,
    by_age: VecDeque<(u64, AccountNonce)>,
}

type AccountNonce = ([u8; 16], [u8; 16]);

impl NonceCache {
    /// Records the pair, or returns false if it was already seen.
    #[allow(dead_code)] // Used by the signature check in the next change.
    fn insert(&mut self, account: [u8; 16], nonce: [u8; 16], now: u64) -> bool {
        while let Some(&(at, key)) = self.by_age.front() {
            if now.saturating_sub(at) < NONCE_TTL {
                break;
            }
            self.seen.remove(&key);
            self.by_age.pop_front();
        }
        let fresh = self.seen.insert((account, nonce));
        if fresh {
            self.by_age.push_back((now, (account, nonce)));
        }
        fresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonces_expire() {
        let mut cache = NonceCache::default();
        assert!(cache.insert([1; 16], [2; 16], 100));
        assert!(cache.insert([3; 16], [2; 16], 100));
        assert!(!cache.insert([1; 16], [2; 16], 100 + NONCE_TTL - 1));
        assert!(cache.insert([1; 16], [2; 16], 100 + NONCE_TTL));
        assert_eq!(cache.seen.len(), 1);
    }
}

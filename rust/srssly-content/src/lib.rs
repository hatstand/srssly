//! The per-feed logic that the iOS app and the web client share (and a
//! future Android app will), written once so they can't drift: how to keep
//! a feed's articles offline, and how to pull an article out of its web
//! page.
//!
//! Everything is a pure function of feed and page text, and the calls are
//! coarse (one per article, not one per DOM node), so they cross cheaply to
//! Swift, WebAssembly, and the JavaScript site scripts in `sites/`. Fetching
//! stays in each client.

pub mod cache_mode;
pub mod detect;
pub mod extract;
pub mod html;

pub use cache_mode::CacheMode;
pub use detect::{FeedItem, detect, effective_mode};
pub use html::ImageRef;

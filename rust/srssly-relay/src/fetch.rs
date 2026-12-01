//! The feed proxy: browsers can't read most feeds directly, because feed
//! sites don't send CORS headers, so the web client fetches them here.

pub mod guard;

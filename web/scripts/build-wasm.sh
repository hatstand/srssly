#!/bin/sh
# Builds the Rust code the web client runs as WebAssembly, writing the JS
# bindings (not checked in) beside the code that loads them:
#   rust/srssly-keys-wasm    -> src/keys/pkg    (the key core)
#   rust/srssly-content-wasm -> src/content/pkg (per-feed logic shared with iOS)
# Needs the wasm32-unknown-unknown target and wasm-bindgen-cli at the
# version Cargo.lock pins (scripts/install-wasm-bindgen.sh installs it).
set -eu
web="$(cd "$(dirname "$0")/.." && pwd)"
rust="${SRSSLY_RUST_DIR:-$web/../rust}"
want="$("$web/scripts/install-wasm-bindgen.sh" --version)"
have="$(wasm-bindgen --version 2>/dev/null | cut -d' ' -f2 || true)"
if [ "$have" != "$want" ]; then
  echo "wasm-bindgen $want is needed (found '${have:-none}'); run scripts/install-wasm-bindgen.sh" >&2
  exit 1
fi
cd "$rust"
rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || true
cargo build --release --locked -p srssly-keys-wasm -p srssly-content-wasm --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir "$web/src/keys/pkg" \
  target/wasm32-unknown-unknown/release/srssly_keys_wasm.wasm
wasm-bindgen --target web --out-dir "$web/src/content/pkg" \
  target/wasm32-unknown-unknown/release/srssly_content_wasm.wasm

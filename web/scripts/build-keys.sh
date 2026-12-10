#!/bin/sh
# Builds the Rust key core (rust/srssly-keys-wasm) to WebAssembly and writes
# the JS bindings to src/keys/pkg, which is not checked in.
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
cargo build --release --locked -p srssly-keys-wasm --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir "$web/src/keys/pkg" \
  target/wasm32-unknown-unknown/release/srssly_keys_wasm.wasm

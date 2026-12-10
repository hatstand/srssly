#!/bin/sh
# Installs the prebuilt wasm-bindgen CLI matching the wasm-bindgen crate in
# rust/Cargo.lock into $1 (default ~/.cargo/bin). The two must match exactly.
# With --version, prints that version and exits.
set -eu
web="$(cd "$(dirname "$0")/.." && pwd)"
lock="${SRSSLY_RUST_DIR:-$web/../rust}/Cargo.lock"
version="$(grep -A1 '^name = "wasm-bindgen"$' "$lock" | sed -n 's/^version = "\(.*\)"$/\1/p')"
if [ "${1:-}" = "--version" ]; then echo "$version"; exit 0; fi
dest="${1:-$HOME/.cargo/bin}"
name="wasm-bindgen-$version-$(uname -m)-unknown-linux-musl"
mkdir -p "$dest"
wget -qO- "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$version/$name.tar.gz" \
  | tar -xz -C "$dest" --strip-components=1 "$name/wasm-bindgen"

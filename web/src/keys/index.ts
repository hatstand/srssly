// The Rust key core (rust/srssly-keys-wasm), built by `npm run keys`.
// Load it once with loadKeys() before calling anything in it.
import init, * as keys from "./pkg/srssly_keys_wasm.js";

export type Keys = typeof keys;
export type { KeysError, RecordKeys, SealedRecord, Session, SignedHeaders } from "./pkg/srssly_keys_wasm.js";

let ready: Promise<Keys> | undefined;

export function loadKeys(): Promise<Keys> {
  ready ??= init().then(() => keys);
  return ready;
}

/** The error code from a key core call (e.g. "decryption_failed"), or undefined for other errors. */
export function keysErrorCode(error: unknown): string | undefined {
  return error instanceof keys.KeysError ? error.code : undefined;
}

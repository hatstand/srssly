// @vitest-environment node
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { initSync, keyringRecordId, prfInput, unlockWithPasskey } from "./pkg/srssly_keys_wasm.js";
import { keysErrorCode } from "./index";

// Node can't fetch the .wasm by URL as the browser does, so hand it the bytes.
initSync({ module: readFileSync(new URL("./pkg/srssly_keys_wasm_bg.wasm", import.meta.url)) });

describe("key core", () => {
  it("gives the passkey PRF input and the keyring record ID", () => {
    // Must match srssly-keys PRF_INPUT, or passkeys would unlock nothing.
    expect(new TextDecoder().decode(prfInput())).toBe("srssly/v1/passkey-prf");
    expect(keyringRecordId()).toEqual(new Uint8Array(32));
  });

  it("reports key core failures by code", () => {
    let caught: unknown;
    try {
      unlockWithPasskey("not json", new Uint8Array(16), new Uint8Array(32));
    } catch (error) {
      caught = error;
    }
    expect(keysErrorCode(caught)).toBe("malformed");
    expect(keysErrorCode(new Error("other"))).toBeUndefined();
  });
});

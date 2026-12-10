// @vitest-environment node
import "fake-indexeddb/auto";
import { openDB } from "idb";
import { describe, expect, it } from "vitest";
import type { Keys, Session } from "../keys";
import { forget, remember, restore } from "./remember";

// Stand-ins for the key core: the "seal" is the device secret and context, so a restore
// only works if the browser derives the same secret again. srssly-keys tests the real seal.
const join = (a: Uint8Array, b: Uint8Array) => new Uint8Array([...a, ...b]);
const session = {
  accountId: "acct",
  sealForDevice: (secret: Uint8Array, context: Uint8Array) => join(secret, context),
} as unknown as Session;
const keys = {
  sessionFromDeviceSeal(keysJson: string, sealed: Uint8Array, secret: Uint8Array, context: Uint8Array) {
    if (secret.length !== 32 || sealed.join() !== join(secret, context).join()) throw new Error("decryption_failed");
    return { keysJson } as unknown as Session;
  },
} as unknown as Keys;

describe("remembered sign-in", () => {
  it("restores the session from the sealed root after a reload", async () => {
    await remember(session, '{"v":1}', "t1");
    const restored = await restore(keys, "t1");
    expect(restored?.keysJson).toBe('{"v":1}');
    expect((restored?.session as unknown as { keysJson: string }).keysJson).toBe('{"v":1}');
  });

  it("keeps the device key unreadable by scripts", async () => {
    await remember(session, "{}", "t2");
    const db = await openDB("t2");
    const stored = await db.get("account", "current");
    db.close();
    expect(stored.deviceKey.extractable).toBe(false);
    await expect(crypto.subtle.exportKey("pkcs8", stored.deviceKey)).rejects.toThrow();
    expect(stored.accountId).toBe("acct");
  });

  it("seals to a new key each time, and forgets", async () => {
    await remember(session, "{}", "t3");
    const db = await openDB("t3");
    const first = await db.get("account", "current");
    await remember(session, "{}", "t3");
    const second = await db.get("account", "current");
    db.close();
    expect(first.context).not.toEqual(second.context);
    await forget("t3");
    expect(await restore(keys, "t3")).toBeUndefined();
  });
});

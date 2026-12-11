// @vitest-environment node
import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import type { RecordKeys, Session, SignedHeaders } from "../keys";
import { fromBase64Url, toBase64Url } from "../relay/base64";
import { RelayClient } from "../relay/client";
import { openLibraryDB } from "../store/db";
import { type Change, KEYRING_ID, pull } from "./pull";

const text = (bytes: Uint8Array) => new TextDecoder().decode(bytes);
const b64 = (s: string) => toBase64Url(new TextEncoder().encode(s));

// Stand-in key core: a keyring "kN" opens bodies "kM|<json>" for any M <= N.
const session = {
  signRequest: () => ({ account: "a", time: "1", nonce: "n", signature: "s", free() {} }) as unknown as SignedHeaders,
  openRecordKeys(body: Uint8Array): RecordKeys {
    const epoch = /^k(\d)$/.exec(text(body))?.[1];
    if (epoch === undefined) throw new Error("decryption_failed");
    return {
      open(_id: Uint8Array, sealed: Uint8Array) {
        const [, bodyEpoch, json] = /^k(\d)\|(.*)$/s.exec(text(sealed)) ?? [];
        if (bodyEpoch === undefined || json === undefined || bodyEpoch > epoch) throw new Error("decryption_failed");
        return new TextEncoder().encode(json);
      },
      free() {},
    } as unknown as RecordKeys;
  },
} as unknown as Session;

const sub = (id: string, title: string) =>
  JSON.stringify({ type: "subscription", id, feedURL: `https://${id}.test/`, title, modifiedAtMs: 1 });
const change = (id: string, version: number, body: string): Change => ({ id: b64(id), version, body: body && b64(body) });
const keyring = (version: number, epoch: number): Change => ({ id: KEYRING_ID, version, body: b64(`k${epoch}`) });

/** A relay answering /v1/changes from a list of pages (or error codes). */
function relay(pages: (Change[] | { more: Change[] } | string)[]) {
  const asked: string[] = [];
  const client = new RelayClient("https://relay.test", session, async (input) => {
    const url = new URL(String(input));
    asked.push(url.searchParams.get("cursor") ?? "-");
    const page = pages.shift();
    if (typeof page === "string") return Response.json({ error: page, message: "" }, { status: 410 });
    const more = page !== undefined && "more" in page;
    return Response.json({ changes: more ? page.more : (page ?? []), cursor: `c${asked.length}`, more });
  });
  return { asked, client };
}

let n = 0;
const fresh = () => openLibraryDB(`pull-${++n}`);

describe("pull", () => {
  it("fetches every page, applies records and tombstones, and keeps the cursor", async () => {
    const db = await fresh();
    const { asked, client } = relay([
      { more: [keyring(1, 1), change("a", 2, `k1|${sub("a", "A")}`), change("b", 3, `k1|${sub("b", "B")}`)] },
      [change("b", 4, "")],
    ]);
    await pull(db, client, session);
    expect(asked).toEqual(["-", "c1"]);
    expect((await db.getAll("subscriptions")).map((s) => s.title)).toEqual(["A"]);
    expect(await db.get("meta", "sync")).toEqual({ cursor: "c2", keyring: b64("k1"), setAside: [] });
  });

  it("sets aside what the keyring can't open yet, and retries with a newer keyring", async () => {
    const db = await fresh();
    await pull(db, relay([[keyring(1, 1), change("a", 2, `k2|${sub("a", "A")}`)]]).client, session);
    expect(await db.count("subscriptions")).toBe(0);
    expect((await db.get("meta", "sync"))?.setAside).toHaveLength(1);
    await pull(db, relay([[keyring(3, 2)]]).client, session);
    expect((await db.getAll("subscriptions")).map((s) => s.title)).toEqual(["A"]);
    expect((await db.get("meta", "sync"))?.setAside).toEqual([]);
  });

  it("fetches everything again when the relay asks for a reset", async () => {
    const db = await fresh();
    await db.put("meta", { cursor: "old", keyring: b64("k1"), setAside: [] }, "sync");
    const { asked, client } = relay(["reset_required", [change("a", 1, `k1|${sub("a", "A")}`)]]);
    await pull(db, client, session);
    expect(asked).toEqual(["old", "-"]);
    expect(await db.count("subscriptions")).toBe(1);
  });

  it("skips records it can't read, and leaves newer types alone", async () => {
    const db = await fresh();
    const unknown = JSON.stringify({ type: "folder", modifiedAtMs: 1 });
    await pull(db, relay([[keyring(1, 1), change("a", 2, "k1|{"), change("b", 3, `k1|${unknown}`)]]).client, session);
    expect(await db.count("subscriptions")).toBe(0);
    expect((await db.get("meta", "sync"))?.setAside).toEqual([]);
    expect(text(fromBase64Url(b64("é")))).toBe("é");
  });

  it("leaves alone a record deleted here whose tombstone hasn't gone yet", async () => {
    const db = await fresh();
    await db.put("meta", { keyring: b64("k1"), setAside: [], deletions: ["a"] }, "sync");
    await pull(db, relay([[change("a", 2, `k1|${sub("a", "A")}`)]]).client, session);
    expect(await db.count("subscriptions")).toBe(0);
    expect((await db.get("meta", "sync"))?.deletions).toEqual(["a"]);
  });
});

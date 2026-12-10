// @vitest-environment node
import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import type { RecordKeys, SealedRecord, Session, SignedHeaders } from "../keys";
import { fromBase64Url, toBase64Url } from "../relay/base64";
import { RelayClient } from "../relay/client";
import { openLibraryDB } from "../store/db";
import type { ArticleState } from "../store/model";
import { applyRemote } from "./apply";
import { push } from "./push";

const enc = (s: string) => new TextEncoder().encode(s);
const dec = (b: Uint8Array) => new TextDecoder().decode(b);
// Stand-in key core: the record ID is the name, and the body is the content as is.
const keys = {
  seal: (name: string, content: Uint8Array) => ({ id: enc(name), body: content, free() {} }) as unknown as SealedRecord,
  open: (_id: Uint8Array, body: Uint8Array) => body,
  free() {},
} as unknown as RecordKeys;
const session = {
  signRequest: () => ({ account: "a", time: "1", nonce: "n", signature: "s", free() {} }) as unknown as SignedHeaders,
  openRecordKeys: () => keys,
} as unknown as Session;

interface Write {
  id: string;
  expected_version: number;
  body: string;
}
/** A relay answering each POST /v1/records with `answer(write)`. */
function relay(answer: (write: Write) => object) {
  const rounds: { name: string; expected: number; content: unknown }[][] = [];
  const client = new RelayClient("https://relay.test", session, async (input, init) => {
    const { writes } = JSON.parse(await new Request(input, init).text()) as { writes: Write[] };
    rounds.push(writes.map((w) => ({ name: dec(fromBase64Url(w.id)), expected: w.expected_version, content: JSON.parse(dec(fromBase64Url(w.body))) })));
    return Response.json({ results: writes.map((w) => ({ id: w.id, ...answer(w) })) });
  });
  return { rounds, client };
}

const state = (key: string, isRead: boolean, modifiedAtMs: number): ArticleState => ({ key, isRead, isStarred: false, modifiedAtMs });
const b64 = (s: string) => toBase64Url(enc(s));
let n = 0;
async function library() {
  const db = await openLibraryDB(`push-${++n}`);
  await db.put("meta", { keyring: b64("k"), setAside: [] }, "sync");
  // "synced" is on the relay at version 4; "edited" was too, then changed here; "new" never was.
  for (const key of ["synced", "edited"]) {
    await applyRemote(db, { id: b64(key), version: 4, content: { type: "articleState", ...state(key, false, 1) } });
  }
  await db.put("states", state("edited", true, 9));
  await db.put("states", state("new", true, 9));
  return db;
}

describe("push", () => {
  it("sends only what changed, at the version last seen, and records the new versions", async () => {
    const db = await library();
    const { rounds, client } = relay(() => ({ status: "ok", version: 10 }));
    await push(db, client, session);
    expect(rounds).toEqual([[
      { name: "edited", expected: 4, content: { type: "articleState", ...state("edited", true, 9) } },
      { name: "new", expected: 0, content: { type: "articleState", ...state("new", true, 9) } },
    ]]);
    expect((await db.get("relay", "new"))?.version).toBe(10);
  });

  it("merges a conflicting write and sends it again", async () => {
    const db = await library();
    await db.delete("states", "new");
    const theirs = { type: "articleState", key: "edited", isRead: false, isStarred: true, modifiedAtMs: 5 };
    const { rounds, client } = relay((w) =>
      w.expected_version === 4 ? { status: "conflict", version: 7, body: b64(JSON.stringify(theirs)) } : { status: "ok", version: 8 },
    );
    await push(db, client, session);
    expect(rounds.map((r) => r.map((w) => [w.expected, w.content]))).toEqual([
      [[4, { type: "articleState", ...state("edited", true, 9) }]],
      [[7, { type: "articleState", key: "edited", isRead: true, isStarred: true, modifiedAtMs: 9 }]],
    ]);
  });

  it("lets a delete from another device win", async () => {
    const db = await library();
    const { client } = relay((w) => (dec(fromBase64Url(w.id)) === "edited" ? { status: "conflict", version: 7, body: "" } : { status: "ok", version: 8 }));
    await push(db, client, session);
    expect(await db.get("states", "edited")).toBeUndefined();
    expect(await db.get("relay", "edited")).toBeUndefined();
  });
});

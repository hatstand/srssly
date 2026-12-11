// @vitest-environment node
import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import type { RecordKeys, SignedHeaders } from "../keys";
import { fromBase64Url, toBase64Url } from "../relay/base64";
import { RelayClient } from "../relay/client";
import { openLibraryDB } from "../store/db";
import type { Subscription } from "../store/model";
import { applyRemote } from "./apply";
import { pushDeletions, removeSubscription } from "./delete";

const enc = (s: string) => new TextEncoder().encode(s);
const dec = (b: Uint8Array) => new TextDecoder().decode(b);
const keys = { recordId: (name: string) => enc(name) } as unknown as RecordKeys;
const signer = {
  signRequest: () => ({ account: "a", time: "1", nonce: "n", signature: "s", free() {} }) as unknown as SignedHeaders,
};
const sub: Subscription = { id: "s1", feedURL: "https://a.test/", title: "A", sortKey: "n", cacheMode: "automatic", addedAtMs: 0, modifiedAtMs: 0 };
let n = 0;

async function subscribed() {
  const db = await openLibraryDB(`delete-${++n}`);
  await applyRemote(db, { id: toBase64Url(enc("s1")), version: 4, content: { type: "subscription", ...sub } });
  await db.put("articles", { key: "s1:1", subscriptionID: "s1", title: "x", dateMs: 0, enclosures: [], firstSeenAtMs: 0 });
  await db.put("articles", { key: "s2:1", subscriptionID: "s2", title: "y", dateMs: 0, enclosures: [], firstSeenAtMs: 0 });
  await db.put("fetchState", { subscriptionID: "s1", lastFetchedAtMs: 1 });
  await db.put("states", { key: "s1:1", isRead: true, isStarred: true, modifiedAtMs: 0 });
  return db;
}

function relay(answers: object[]) {
  const sent: { name: string; expected: number; body: string }[] = [];
  const client = new RelayClient("https://relay.test", signer, async (input, init) => {
    const { writes } = JSON.parse(await new Request(input, init).text()) as { writes: { id: string; expected_version: number; body: string }[] };
    sent.push(...writes.map((w) => ({ name: dec(fromBase64Url(w.id)), expected: w.expected_version, body: w.body })));
    return Response.json({ results: writes.map((w) => ({ id: w.id, ...answers.shift() })) });
  });
  return { sent, client };
}

describe("removeSubscription", () => {
  it("removes the feed and its articles here, keeps article states, and queues the tombstone", async () => {
    const db = await subscribed();
    await removeSubscription(db, "s1");
    expect(await db.get("subscriptions", "s1")).toBeUndefined();
    expect((await db.getAll("articles")).map((a) => a.key)).toEqual(["s2:1"]);
    expect(await db.get("fetchState", "s1")).toBeUndefined();
    expect(await db.get("states", "s1:1")).toBeDefined();
    expect((await db.get("meta", "sync"))?.deletions).toEqual(["s1"]);
  });
});

describe("pushDeletions", () => {
  it("writes a tombstone at the version last seen", async () => {
    const db = await subscribed();
    await removeSubscription(db, "s1");
    const { sent, client } = relay([{ status: "ok", version: 5 }]);
    await pushDeletions(db, client, keys);
    expect(sent).toEqual([{ name: "s1", expected: 4, body: "" }]);
    expect((await db.get("meta", "sync"))?.deletions).toEqual([]);
    expect(await db.get("relay", "s1")).toBeUndefined();
  });

  it("deletes anyway what another device changed, and stops at another device's delete", async () => {
    const db = await subscribed();
    await removeSubscription(db, "s1");
    const changed = relay([{ status: "conflict", version: 9, body: "c2VhbGVk" }, { status: "ok", version: 10 }]);
    await pushDeletions(db, changed.client, keys);
    expect(changed.sent.map((w) => w.expected)).toEqual([4, 9]);
    await removeSubscription(db, "s1");
    const deleted = relay([{ status: "conflict", version: 11, body: "" }]);
    await pushDeletions(db, deleted.client, keys);
    expect((await db.get("meta", "sync"))?.deletions).toEqual([]);
  });
});

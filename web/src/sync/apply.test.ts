// @vitest-environment node
import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import { openLibraryDB } from "../store/db";
import type { Subscription } from "../store/model";
import { applyRemote } from "./apply";
import type { RecordContent } from "./record";

const sub: Subscription = {
  id: "s1",
  feedURL: "https://a.test/feed",
  title: "A",
  sortKey: "n",
  cacheMode: "automatic",
  addedAtMs: 1,
  modifiedAtMs: 1,
};
const record = (changes: Partial<Subscription> = {}): RecordContent => ({ type: "subscription", ...sub, ...changes });
let n = 0;
const fresh = () => openLibraryDB(`test-${++n}`);

describe("applyRemote", () => {
  it("stores a new record and remembers its version and base", async () => {
    const db = await fresh();
    await applyRemote(db, { id: "ID1", version: 3, content: record() });
    expect(await db.get("subscriptions", "s1")).toEqual(sub);
    expect(await db.get("relay", "s1")).toEqual({ name: "s1", id: "ID1", version: 3, base: record() });
  });

  it("replaces an unedited copy, and ignores older versions", async () => {
    const db = await fresh();
    await applyRemote(db, { id: "ID1", version: 3, content: record() });
    await applyRemote(db, { id: "ID1", version: 5, content: record({ title: "B", modifiedAtMs: 2 }) });
    await applyRemote(db, { id: "ID1", version: 4, content: record({ title: "old" }) });
    expect(await db.get("subscriptions", "s1")).toMatchObject({ title: "B", modifiedAtMs: 2 });
  });

  it("takes an older version in a fetch from no cursor, after a relay restore", async () => {
    const db = await fresh();
    await applyRemote(db, { id: "ID1", version: 5, content: record() });
    await applyRemote(db, { id: "ID1", version: 5, content: record({ title: "same version" }) }, true);
    await applyRemote(db, { id: "ID1", version: 2, content: record({ title: "restored", modifiedAtMs: 2 }) }, true);
    expect(await db.get("subscriptions", "s1")).toMatchObject({ title: "restored" });
    expect((await db.get("relay", "s1"))?.version).toBe(2);
  });

  it("merges with local edits the relay hasn't seen", async () => {
    const db = await fresh();
    await applyRemote(db, { id: "ID1", version: 3, content: record() });
    await db.put("subscriptions", { ...sub, folder: "Comics", modifiedAtMs: 10 });
    await applyRemote(db, { id: "ID1", version: 4, content: record({ title: "B", modifiedAtMs: 5 }) });
    expect(await db.get("subscriptions", "s1")).toEqual({ ...sub, title: "B", folder: "Comics", modifiedAtMs: 10 });
    expect((await db.get("relay", "s1"))?.base).toEqual(record({ title: "B", modifiedAtMs: 5 }));
  });

  it("merges a local record the relay already had before we saw it", async () => {
    const db = await fresh();
    await db.put("subscriptions", { ...sub, title: "Mine", modifiedAtMs: 10 });
    await applyRemote(db, { id: "ID1", version: 1, content: record({ title: "Theirs", modifiedAtMs: 5 }) });
    expect(await db.get("subscriptions", "s1")).toMatchObject({ title: "Mine" });
  });

  it("deletes on a tombstone", async () => {
    const db = await fresh();
    await applyRemote(db, { id: "ID1", version: 3, content: record() });
    await applyRemote(db, { id: "ID9", version: 4, content: undefined });
    await applyRemote(db, { id: "ID1", version: 4, content: undefined });
    expect(await db.get("subscriptions", "s1")).toBeUndefined();
    expect(await db.count("relay")).toBe(0);
  });
});

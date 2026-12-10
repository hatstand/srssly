// @vitest-environment node
import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import { openLibraryDB } from "../store/db";
import { Library } from "../store/library";
import type { Subscription } from "../store/model";
import { SyncLoop } from "./loop";

let n = 0;
const library = async () => new Library(await openLibraryDB(`loop-${++n}`));
const sub = (id: string, sortKey: string): Subscription => ({
  id, feedURL: `https://${id}.test/`, title: id, sortKey, cacheMode: "automatic", addedAtMs: 0, modifiedAtMs: 0,
});

describe("Library", () => {
  it("loads subscriptions in sort-key order and article states by key", async () => {
    const lib = await library();
    await lib.db.put("subscriptions", sub("b", "n"));
    await lib.db.put("subscriptions", sub("a", "t"));
    await lib.db.put("subscriptions", sub("c", "g"));
    await lib.db.put("states", { key: "a:1", isRead: true, isStarred: false, modifiedAtMs: 0 });
    const before = lib.snapshot();
    await lib.reload();
    expect(lib.subscriptions.map((s) => s.id)).toEqual(["c", "b", "a"]);
    expect(lib.states.get("a:1")?.isRead).toBe(true);
    expect(lib.snapshot()).toBeGreaterThan(before);
  });
});

describe("SyncLoop", () => {
  it("syncs on start and when the page comes back into view, one run at a time", async () => {
    const lib = await library();
    let runs = 0;
    let release: () => void = () => {};
    const loop = new SyncLoop(lib, () => {
      runs++;
      return new Promise<void>((resolve) => (release = resolve));
    });
    const doc = Object.assign(new EventTarget(), { visibilityState: "visible" }) as unknown as Document;
    const stop = loop.start(60_000, doc);
    expect(lib.sync).toEqual({ state: "syncing" });
    doc.dispatchEvent(new Event("visibilitychange"));
    const done = loop.syncNow();
    release();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(runs).toBe(2);
    release();
    await done;
    expect(runs).toBe(2);
    expect(lib.sync).toEqual({ state: "idle" });
    stop();
  });

  it("reports a failed sync and still shows what it has", async () => {
    const lib = await library();
    await lib.db.put("subscriptions", sub("a", "n"));
    await new SyncLoop(lib, () => Promise.reject(new Error("offline"))).syncNow();
    expect(lib.sync).toEqual({ state: "failed", message: "offline" });
    expect(lib.subscriptions).toHaveLength(1);
  });
});

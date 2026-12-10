import { renderToString } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Library } from "../store/library";
import type { Subscription } from "../store/model";
import { Home } from "./Home";

const sub = (id: string, title: string, folder?: string): Subscription => ({
  id, feedURL: `https://${id}.test/feed`, title, sortKey: "n", cacheMode: "automatic", addedAtMs: 0, modifiedAtMs: 0,
  ...(folder ? { folder } : {}),
});
const render = (library: Partial<Library>) =>
  renderToString(<Home library={library as Library} onSyncNow={() => {}} onSignOut={() => {}} />);

describe("Home", () => {
  it("lists subscriptions under their folders, falling back to the feed URL", () => {
    const html = render({ loaded: true, sync: { state: "idle" }, subscriptions: [sub("a", "xkcd", "Comics"), sub("b", ""), sub("c", "SMBC", "Comics")] });
    expect(html).toMatch(/<h2>Comics<\/h2><ul><li[^>]*>xkcd<\/li><li[^>]*>SMBC<\/li><\/ul>/);
    expect(html).toContain("https://b.test/feed");
  });

  it("says when it's syncing an empty library, and when sync failed", () => {
    expect(render({ loaded: true, sync: { state: "syncing" }, subscriptions: [] })).toContain("Syncing…");
    expect(render({ loaded: true, sync: { state: "idle" }, subscriptions: [] })).toContain("No subscriptions yet.");
    expect(render({ loaded: true, sync: { state: "failed", message: "offline" }, subscriptions: [] })).toContain("offline");
  });
});

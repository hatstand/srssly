import { renderToString } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { DB } from "../store/db";
import { Library } from "../store/library";
import type { Subscription } from "../store/model";
import { Home } from "./Home";

const sub = (id: string, title: string, folder?: string): Subscription => ({
  id, feedURL: `https://${id}.test/feed`, title, sortKey: "n", cacheMode: "automatic", addedAtMs: 0, modifiedAtMs: 0,
  ...(folder ? { folder } : {}),
});
const render = (library: Partial<Library>) =>
  renderToString(<Home library={Object.assign(new Library({} as DB), library)} onSyncNow={async () => {}} onSignOut={() => {}} onAdd={async () => ""} onRemove={async () => {}} />);

describe("Home", () => {
  it("lists subscriptions under their folders, falling back to the feed URL", () => {
    const html = render({ loaded: true, sync: { state: "idle" }, subscriptions: [sub("a", "xkcd", "Comics"), sub("b", ""), sub("c", "SMBC", "Comics")] });
    expect(html).toMatch(/<h2>Comics<\/h2><ul><li><button[^>]*><span[^>]*>xkcd<\/span><\/button>.*?<\/li><li><button[^>]*><span[^>]*>SMBC/);
    expect(html).toContain("https://b.test/feed");
    // A bare domain must get past the browser's own form check.
    expect(html).toMatch(/<input type="text" inputMode="url"/);
  });

  it("shows unread counts and a feed's last error", () => {
    const html = render({
      loaded: true,
      subscriptions: [sub("a", "xkcd")],
      articles: [
        { key: "a:1", subscriptionID: "a", title: "1", dateMs: 2, enclosures: [], firstSeenAtMs: 0 },
        { key: "a:2", subscriptionID: "a", title: "2", dateMs: 1, enclosures: [], firstSeenAtMs: 0 },
      ],
      states: new Map([["a:2", { key: "a:2", isRead: true, isStarred: false, modifiedAtMs: 0 }]]),
      fetchStates: new Map([["a", { subscriptionID: "a", lastError: "HTTP 404" }]]),
    });
    expect(html).toMatch(/xkcd<\/span><span class="failing">⚠<\/span><span class="count">1<\/span>/);
    expect(html).toContain('title="HTTP 404"');
  });

  it("says when it's syncing an empty library, and when sync failed", () => {
    expect(render({ loaded: true, sync: { state: "syncing" }, subscriptions: [] })).toContain("Syncing…");
    expect(render({ loaded: true, sync: { state: "idle" }, subscriptions: [] })).toContain("No subscriptions yet.");
    expect(render({ loaded: true, sync: { state: "failed", message: "offline" }, subscriptions: [] })).toContain("offline");
  });
});

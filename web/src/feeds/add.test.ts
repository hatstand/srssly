import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import { canonicalKey, subscriptionID } from "../core/feedURL";
import type { SignedHeaders } from "../keys";
import { RelayClient } from "../relay/client";
import { openLibraryDB } from "../store/db";
import { addSubscription } from "./add";
import { discoverFeeds } from "./parse";

const signer = {
  signRequest: () => ({ account: "a", time: "1", nonce: "n", signature: "s", free() {} }) as unknown as SignedHeaders,
};
const pages: Record<string, string> = {
  "example.com": '<html><head><link rel="alternate" type="application/rss+xml" href="/feed.xml"></head></html>',
  "example.com/feed.xml": '<rss version="2.0"><channel><title>Example</title><link>https://example.com/</link><item><guid>1</guid><title>One</title></item></channel></rss>',
  "example.com/about": "<html><body>No feeds</body></html>",
};
const relay = new RelayClient("https://relay.test", signer, async (input) => {
  const url = new URL(String(input)).searchParams.get("url") ?? "";
  const page = pages[canonicalKey(url)];
  return new Response(page ?? "missing", { status: page ? 200 : 404, headers: { "Srssly-Upstream-Status": page ? "200" : "404" } });
});
let n = 0;

describe("addSubscription", () => {
  it("follows a site to the feed it advertises, and adds it at the end with its articles", async () => {
    const db = await openLibraryDB(`add-${++n}`);
    await db.put("subscriptions", { id: "x", feedURL: "https://x.test/", title: "X", sortKey: "n", cacheMode: "automatic", addedAtMs: 0, modifiedAtMs: 0 });
    const sub = await addSubscription(db, relay, "example.com", "News", 1000);
    expect(sub).toEqual({
      id: await subscriptionID("https://example.com/feed.xml"),
      feedURL: "https://example.com/feed.xml",
      siteURL: "https://example.com/",
      title: "Example",
      folder: "News",
      sortKey: "u",
      cacheMode: "automatic",
      addedAtMs: 1000,
      modifiedAtMs: 1000,
    });
    expect(await db.get("subscriptions", sub.id)).toEqual(sub);
    expect((await db.getAllFromIndex("articles", "bySubscription", sub.id)).map((a) => a.title)).toEqual(["One"]);
    expect(await db.get("fetchState", sub.id)).toEqual({ subscriptionID: sub.id, lastFetchedAtMs: 1000 });
  });

  it("returns a subscription it already has, and explains failures", async () => {
    const db = await openLibraryDB(`add-${++n}`);
    const first = await addSubscription(db, relay, "https://example.com/feed.xml", undefined, 1);
    expect(await addSubscription(db, relay, "http://www.example.com/feed.xml/", undefined, 2)).toEqual(first);
    await expect(addSubscription(db, relay, "https://example.com/about")).rejects.toThrow("doesn't point to a feed");
    await expect(addSubscription(db, relay, "https://example.com/gone")).rejects.toThrow("HTTP 404");
  });
});

describe("discoverFeeds", () => {
  it("finds advertised feeds, resolved and without repeats", () => {
    const html = `<link rel="alternate" type="application/atom+xml" href="/atom">
      <link rel="Alternate home" type="application/rss+xml" href="https://b.test/rss"><link rel="alternate" type="application/atom+xml" href="/atom">
      <link rel="stylesheet" type="text/css" href="/s.css">`;
    expect(discoverFeeds(html, "https://a.test/blog/")).toEqual(["https://a.test/atom", "https://b.test/rss"]);
  });
});

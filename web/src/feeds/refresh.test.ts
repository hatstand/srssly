import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import type { SignedHeaders } from "../keys";
import { RelayClient } from "../relay/client";
import { openLibraryDB } from "../store/db";
import type { Subscription } from "../store/model";
import { REFRESH_INTERVAL_MS, refreshDue, type RefreshProgress } from "./refresh";

const signer = {
  signRequest: () => ({ account: "a", time: "1", nonce: "n", signature: "s", free() {} }) as unknown as SignedHeaders,
};
const rss = (items: string) =>
  `<rss version="2.0"><channel><title>Example</title><link>https://example.com/</link>${items}</channel></rss>`;

/** A relay whose proxy serves `answer(url, request)`. */
function relay(answer: (url: string, request: Request) => Response) {
  const fetched: string[] = [];
  const client = new RelayClient("https://relay.test", signer, async (input, init) => {
    const request = new Request(input, init);
    const url = new URL(request.url).searchParams.get("url") ?? "";
    fetched.push(url);
    return answer(url, request);
  });
  return { fetched, client };
}
const upstream = (status: number, body: string | null, headers: Record<string, string> = {}) =>
  new Response(body, { status, headers: { "Srssly-Upstream-Status": String(status), ...headers } });

const sub: Subscription = {
  id: "6f1c2d3e-0000-4000-8000-000000000001", feedURL: "http://example.com/rss", title: "", sortKey: "n",
  cacheMode: "automatic", addedAtMs: 0, modifiedAtMs: 0,
};
let n = 0;
const now = 1_800_000_000_000;

describe("refreshDue", () => {
  it("stores the feed's articles and fills in the subscription", async () => {
    const db = await openLibraryDB(`refresh-${++n}`);
    await db.put("subscriptions", sub);
    const items = `<item><guid>1</guid><title>One</title><pubDate>Tue, 14 Nov 2023 22:13:20 GMT</pubDate></item>
      <item><link>https://example.com/2</link></item><item><guid>1</guid><title>Dup</title></item>`;
    const { client } = relay(() =>
      upstream(200, rss(items), { ETag: '"e1"', "Srssly-Permanent-Url": "https://example.com/rss" }),
    );
    await refreshDue(db, client, now);
    const articles = await db.getAll("articles");
    expect(articles.map((a) => [a.title, a.dateMs])).toEqual(expect.arrayContaining([["One", 1_700_000_000_000], ["https://example.com/2", now]]));
    expect(articles).toHaveLength(2);
    expect(await db.get("subscriptions", sub.id)).toEqual({
      ...sub, title: "Example", siteURL: "https://example.com/", feedURL: "https://example.com/rss", modifiedAtMs: now,
    });
    expect(await db.get("fetchState", sub.id)).toEqual({ subscriptionID: sub.id, url: "https://example.com/rss", lastFetchedAtMs: now, etag: '"e1"' });
  });

  it("waits 15 minutes between fetches, sends validators, and keeps errors", async () => {
    const db = await openLibraryDB(`refresh-${++n}`);
    await db.put("subscriptions", { ...sub, title: "Mine" });
    await db.put("fetchState", { subscriptionID: sub.id, url: sub.feedURL, lastFetchedAtMs: now, etag: '"e1"' });
    const seen: (string | null)[] = [];
    const { fetched, client } = relay((_, request) => {
      seen.push(request.headers.get("If-None-Match"));
      return upstream(304, null);
    });
    await refreshDue(db, client, now + REFRESH_INTERVAL_MS - 1);
    expect(fetched).toEqual([]);
    await refreshDue(db, client, now + REFRESH_INTERVAL_MS);
    expect(seen).toEqual(['"e1"']);
    expect(await db.get("fetchState", sub.id)).toMatchObject({ etag: '"e1"', lastFetchedAtMs: now + REFRESH_INTERVAL_MS });

    const failing = relay(() => upstream(500, "oops")).client;
    await refreshDue(db, failing, now + 3 * REFRESH_INTERVAL_MS);
    expect(await db.get("fetchState", sub.id)).toMatchObject({ lastError: "HTTP 500", etag: '"e1"' });
    expect((await db.get("subscriptions", sub.id))?.title).toBe("Mine");
  });

  it("fetches a feed at once, without the old validators, when its URL changed", async () => {
    const db = await openLibraryDB(`refresh-${++n}`);
    await db.put("subscriptions", { ...sub, feedURL: "https://new.test/rss" });
    await db.put("fetchState", { subscriptionID: sub.id, url: sub.feedURL, lastFetchedAtMs: now, etag: '"e1"' });
    const seen: (string | null)[] = [];
    const { fetched, client } = relay((_, request) => {
      seen.push(request.headers.get("If-None-Match"));
      return upstream(500, "oops");
    });
    await refreshDue(db, client, now + 1);
    expect([fetched, seen]).toEqual([["https://new.test/rss"], [null]]);
    // The failure is the new URL's, so it waits its turn.
    expect(await db.get("fetchState", sub.id)).toEqual({ subscriptionID: sub.id, url: "https://new.test/rss", lastFetchedAtMs: now + 1, lastError: "HTTP 500" });
    await refreshDue(db, client, now + 2);
    expect(fetched).toHaveLength(1);
  });

  it("doesn't undo a URL change made while the old URL was being fetched", async () => {
    const db = await openLibraryDB(`refresh-${++n}`);
    await db.put("subscriptions", sub);
    const client = new RelayClient("https://relay.test", signer, async () => {
      await db.put("subscriptions", { ...sub, feedURL: "https://new.test/rss" });
      return upstream(200, rss(""), { "Srssly-Permanent-Url": "https://example.com/rss" });
    });
    await refreshDue(db, client, now);
    expect((await db.get("subscriptions", sub.id))?.feedURL).toBe("https://new.test/rss");
  });

  it("reports progress feed by feed, and nothing when no feed is due", async () => {
    const db = await openLibraryDB(`refresh-${++n}`);
    await db.put("subscriptions", { ...sub, title: "Good" });
    await db.put("subscriptions", { ...sub, id: "b", feedURL: "https://bad.test/rss" });
    const { client } = relay((url) =>
      url.includes("bad") ? upstream(500, "oops") : upstream(200, rss("<item><guid>1</guid></item><item><guid>2</guid></item>")),
    );
    const reports: RefreshProgress[] = [];
    await refreshDue(db, client, now, (p) => reports.push(p));
    expect(reports[0]).toEqual({ total: 2, done: 0, failed: 0, newArticles: 0, fetching: ["Good"], finished: false });
    expect(reports[1]?.fetching).toEqual(["Good", "https://bad.test/rss"]);
    expect(reports.map((p) => p.done)).toEqual([0, 0, 1, 2, 2]);
    expect(reports.at(-1)).toEqual({ total: 2, done: 2, failed: 1, newArticles: 2, fetching: [], finished: true });

    await refreshDue(db, client, now + 1, (p) => reports.push(p));
    expect(reports).toHaveLength(5);
    // The same articles again aren't new.
    await refreshDue(db, client, now + REFRESH_INTERVAL_MS, (p) => reports.push(p));
    expect(reports.at(-1)?.newArticles).toBe(0);
  });

  it("keeps bonus images from the page when the item is stored again", async () => {
    const db = await openLibraryDB(`refresh-${++n}`);
    await db.put("subscriptions", sub);
    const { client } = relay(() => upstream(200, rss("<item><guid>1</guid><title>One</title></item>")));
    await refreshDue(db, client, now);
    const [first] = await db.getAll("articles");
    const bonusImages = [{ url: "https://example.com/after.png" }];
    await db.put("articles", { ...first!, bonusImages, bonusVisible: true });
    await refreshDue(db, client, now + REFRESH_INTERVAL_MS);
    expect((await db.getAll("articles"))[0]).toMatchObject({ bonusImages, bonusVisible: true });
  });
});

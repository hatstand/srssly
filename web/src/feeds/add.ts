import { canonicalKey, subscriptionID } from "../core/feedURL";
import { keyBetween } from "../core/sortKey";
import type { RelayClient } from "../relay/client";
import type { DB } from "../store/db";
import type { Subscription } from "../store/model";
import { fetchViaRelay, type FetchResult } from "./fetch";
import { discoverFeeds, parseFeed } from "./parse";
import { upsertArticles } from "./refresh";
import { FeedError, type ParsedFeed } from "./types";

/** Fetches a URL as a feed; a web page is followed to the first feed it advertises. */
async function fetchFeed(relay: RelayClient, url: string): Promise<{ feedURL: string; feed: ParsedFeed; result: FetchResult & { status: "ok" } }> {
  const result = await fetchViaRelay(relay, url);
  if (result.status !== "ok") throw new Error("The site answered 304 to a fresh request.");
  try {
    return { feedURL: result.permanentURL ?? url, feed: parseFeed(result.text, result.finalURL), result };
  } catch (error) {
    if (!(error instanceof FeedError) || error.detail.kind !== "htmlPage") throw error;
    const [advertised] = discoverFeeds(result.text, result.finalURL);
    if (advertised === undefined || advertised === url) throw new Error("That page doesn't point to a feed.");
    return fetchFeed(relay, advertised);
  }
}

/** Subscribes to a feed by its URL or its site's, at the end of the list. Synced: the
 *  ID comes from the feed URL, so a feed already added on another device is the same
 *  subscription. Returns it, new or existing. */
export async function addSubscription(db: DB, relay: RelayClient, input: string, folder?: string, nowMs = Date.now()): Promise<Subscription> {
  const url = /^[a-z][a-z0-9+.-]*:/i.test(input.trim()) ? input.trim() : `https://${input.trim()}`;
  const { feedURL, feed, result } = await fetchFeed(relay, url);
  const subs = await db.getAll("subscriptions");
  const existing = subs.find((s) => canonicalKey(s.feedURL) === canonicalKey(feedURL));
  if (existing) return existing;
  let id = await subscriptionID(feedURL);
  // A feed keeps its ID when its URL changes, so the one that began here may still have it.
  if (subs.some((s) => s.id === id)) id = crypto.randomUUID();
  const last = subs.map((s) => s.sortKey).sort().at(-1);
  const sub: Subscription = {
    id,
    feedURL,
    title: feed.title ?? "",
    sortKey: keyBetween(last, undefined),
    cacheMode: "automatic",
    addedAtMs: nowMs,
    modifiedAtMs: nowMs,
    ...(feed.siteURL ? { siteURL: feed.siteURL } : {}),
    ...(folder ? { folder } : {}),
  };
  await db.put("subscriptions", sub);
  await db.put("fetchState", { subscriptionID: id, url: feedURL, lastFetchedAtMs: nowMs, ...result.validators });
  await upsertArticles(db, id, feed, nowMs);
  return sub;
}

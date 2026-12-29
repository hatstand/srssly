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

const typedURL = (input: string) => (/^[a-z][a-z0-9+.-]*:/i.test(input.trim()) ? input.trim() : `https://${input.trim()}`);

/** Points a subscription at another feed, given by its URL or its site's, once that is
 *  known to work. Synced. It keeps its ID, and so its articles and their read and starred
 *  state, as when a feed moves permanently. Aborting before the feed is found changes
 *  nothing. */
export async function changeFeedURL(db: DB, relay: RelayClient, id: string, input: string, signal?: AbortSignal, nowMs = Date.now()): Promise<void> {
  const { feedURL, feed, result } = await fetchFeed(relay, typedURL(input));
  signal?.throwIfAborted();
  const tx = db.transaction(["subscriptions", "fetchState"], "readwrite");
  const subs = await tx.objectStore("subscriptions").getAll();
  const other = subs.find((s) => s.id !== id && canonicalKey(s.feedURL) === canonicalKey(feedURL));
  if (other) throw new Error(`You're already subscribed to that feed, as ${other.title || other.feedURL}.`);
  const sub = subs.find((s) => s.id === id);
  if (sub === undefined) throw new Error("This feed was removed.");
  await tx.objectStore("subscriptions").put({ ...sub, feedURL, ...(feed.siteURL ? { siteURL: feed.siteURL } : {}), modifiedAtMs: nowMs });
  await tx.objectStore("fetchState").put({ subscriptionID: id, url: feedURL, lastFetchedAtMs: nowMs, ...result.validators });
  await tx.done;
  await upsertArticles(db, id, feed, nowMs);
}

/** Subscribes to a feed by its URL or its site's, at the end of the list. Synced: the
 *  ID comes from the feed URL, so a feed already added on another device is the same
 *  subscription. Returns it, new or existing. */
export async function addSubscription(db: DB, relay: RelayClient, input: string, folder?: string, nowMs = Date.now()): Promise<Subscription> {
  const { feedURL, feed, result } = await fetchFeed(relay, typedURL(input));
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

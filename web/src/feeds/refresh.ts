import { articleKey } from "../core/articleKey";
import type { RelayClient } from "../relay/client";
import type { DB } from "../store/db";
import type { Article, FetchState, Subscription } from "../store/model";
import { fetchViaRelay } from "./fetch";
import { parseFeed } from "./parse";
import { itemDate, type ParsedFeed } from "./types";

/** As on iOS: a feed isn't fetched again within 15 minutes. */
export const REFRESH_INTERVAL_MS = 15 * 60_000;

/** How far a refresh has got, for showing while it runs. */
export interface RefreshProgress {
  /** Feeds this refresh fetches. */
  total: number;
  /** Feeds fetched so far, failed ones included. */
  done: number;
  failed: number;
  newArticles: number;
  /** Names of the feeds being fetched now, oldest first. */
  fetching: string[];
  finished: boolean;
}

/** Fetches due feeds, six at a time. Each feed's failure is kept in its fetch state.
 *  Reports progress only when a feed is due, ending with a `finished` report. */
export async function refreshDue(
  db: DB,
  relay: RelayClient,
  nowMs = Date.now(),
  onProgress: (progress: RefreshProgress) => void = () => {},
): Promise<void> {
  const states = new Map((await db.getAll("fetchState")).map((s) => [s.subscriptionID, s]));
  const due = (await db.getAll("subscriptions")).filter((sub) => {
    // A feed whose URL was changed, here or on another device, starts afresh: the old
    // URL's validators could have the new one answer 304 forever.
    if (states.get(sub.id)?.url !== sub.feedURL) states.delete(sub.id);
    return nowMs - (states.get(sub.id)?.lastFetchedAtMs ?? 0) >= REFRESH_INTERVAL_MS;
  });
  if (due.length === 0) return;
  const progress = { total: due.length, done: 0, failed: 0, newArticles: 0 };
  const fetching = new Set<Subscription>();
  const report = (finished = false) =>
    onProgress({ ...progress, fetching: [...fetching].map((sub) => sub.title || sub.feedURL), finished });
  const worker = async () => {
    for (let sub = due.shift(); sub; sub = due.shift()) {
      fetching.add(sub);
      report();
      const { newArticles, failed } = await refreshFeed(db, relay, sub, states.get(sub.id), nowMs);
      fetching.delete(sub);
      progress.done++;
      progress.newArticles += newArticles;
      if (failed) progress.failed++;
      report();
    }
  };
  try {
    await Promise.all(Array.from({ length: Math.min(6, due.length) }, worker));
  } finally {
    report(true);
  }
}

async function refreshFeed(
  db: DB,
  relay: RelayClient,
  sub: Subscription,
  prior: FetchState | undefined,
  nowMs: number,
): Promise<{ newArticles: number; failed: boolean }> {
  let newArticles = 0;
  const state: FetchState = { ...prior, subscriptionID: sub.id, url: sub.feedURL, lastFetchedAtMs: nowMs };
  try {
    const result = await fetchViaRelay(relay, sub.feedURL, {
      ...(prior?.etag ? { etag: prior.etag } : {}),
      ...(prior?.lastModified ? { lastModified: prior.lastModified } : {}),
    });
    delete state.lastError;
    delete state.etag;
    delete state.lastModified;
    Object.assign(state, result.validators);
    if (result.status === "ok") {
      const feed = parseFeed(result.text, result.finalURL);
      await updateSubscription(db, sub, feed, result.permanentURL, nowMs);
      state.url = result.permanentURL ?? sub.feedURL;
      newArticles = await upsertArticles(db, sub.id, feed, nowMs);
    }
  } catch (error) {
    state.lastError = error instanceof Error ? error.message : String(error);
  }
  await db.put("fetchState", state);
  return { newArticles, failed: state.lastError !== undefined };
}

/** Fills an empty title or site URL from the feed, and follows a permanent move. Synced,
 *  so other devices get them too. */
async function updateSubscription(db: DB, fetched: Subscription, feed: ParsedFeed, movedTo: string | undefined, nowMs: number) {
  const tx = db.transaction("subscriptions", "readwrite");
  const sub = await tx.store.get(fetched.id);
  // Gone, or given another URL while the old one was being fetched.
  if (sub === undefined || sub.feedURL !== fetched.feedURL) return tx.done;
  const next = { ...sub };
  if (!sub.title && feed.title) next.title = feed.title;
  if (sub.siteURL === undefined && feed.siteURL) next.siteURL = feed.siteURL;
  if (movedTo && movedTo !== sub.feedURL) next.feedURL = movedTo;
  if (next.title !== sub.title || next.siteURL !== sub.siteURL || next.feedURL !== sub.feedURL) {
    await tx.store.put({ ...next, modifiedAtMs: nowMs });
  }
  return tx.done;
}

/** Adds new items and updates changed ones; publishers fix typos and add content later.
 *  Returns how many were new. */
export async function upsertArticles(db: DB, subscriptionID: string, feed: ParsedFeed, nowMs: number): Promise<number> {
  const keyed: [string, ParsedFeed["items"][number]][] = [];
  for (const item of feed.items) {
    keyed.push([await articleKey(subscriptionID, { guid: item.guid, link: item.link, title: item.title, date: itemDate(item) }), item]);
  }
  const tx = db.transaction("articles", "readwrite");
  const seen = new Set<string>();
  let added = 0;
  for (const [key, item] of keyed) {
    if (seen.has(key)) continue;
    seen.add(key);
    const old = await tx.store.get(key);
    if (!old) added++;
    const firstSeenAtMs = old?.firstSeenAtMs ?? nowMs;
    const article: Article = {
      key,
      subscriptionID,
      title: item.title ?? item.link ?? "Untitled",
      // Undated items sort by when they were first seen.
      dateMs: Math.min(itemDate(item)?.getTime() ?? old?.dateMs ?? firstSeenAtMs, nowMs),
      enclosures: item.enclosures,
      firstSeenAtMs,
      ...(item.guid ? { guid: item.guid } : {}),
      ...(item.link ? { link: item.link } : {}),
      ...(item.author ? { author: item.author } : {}),
      ...(item.summaryHTML ? { summaryHTML: item.summaryHTML } : {}),
      ...(item.contentHTML ? { contentHTML: item.contentHTML } : {}),
      // Fetched from the article's page, not the feed.
      ...(old?.bonusImages ? { bonusImages: old.bonusImages } : {}),
      ...(old?.bonusVisible ? { bonusVisible: old.bonusVisible } : {}),
      ...(old?.extractedHTML ? { extractedHTML: old.extractedHTML } : {}),
      ...(old?.extractorVersion ? { extractorVersion: old.extractorVersion } : {}),
      ...(old?.pageLoadedAtMs ? { pageLoadedAtMs: old.pageLoadedAtMs } : {}),
    };
    await tx.store.put(article);
  }
  await tx.done;
  return added;
}

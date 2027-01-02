import type { PageUpdate } from "../feeds/page";
import type { RefreshProgress } from "../feeds/refresh";
import { type SiteInfo, siteFor } from "../sites";
import type { DB } from "./db";
import type { Article, ArticleState, FetchState, Subscription } from "./model";
import { Signal } from "./signal";

/** Goes up when article extraction improves, so pages read before are read again. */
const EXTRACTOR_VERSION = 1;

/** What deciding whether an article needs its page takes. */
export interface PageContext {
  /** The subscription's choice. */
  cacheMode: string;
  site: SiteInfo | undefined;
  /** The feed's latest articles, newest first. */
  recent: Article[];
}

/** What the user can change about a feed. */
export interface SubscriptionEdit {
  /** Blank keeps the name it has. */
  title: string;
  /** Blank or undefined for none. */
  folder: string | undefined;
}

export type SyncStatus = { state: "idle" } | { state: "syncing" } | { state: "failed"; message: string };

/** What the UI shows, held in memory and read from IndexedDB, so the app renders from what
 *  it already has and never waits on the network. Subscribe with useSyncExternalStore on
 *  `version`. */
export class Library {
  subscriptions: Subscription[] = [];
  states = new Map<string, ArticleState>();
  /** Newest first. */
  articles: Article[] = [];
  fetchStates = new Map<string, FetchState>();
  sync: SyncStatus = { state: "idle" };
  loaded = false;
  /** The feed refresh running or just finished. On its own, as it changes with every feed
   *  and the rest of the UI needn't render again for that. */
  readonly refresh = new Signal<RefreshProgress | undefined>(undefined);

  readonly db: DB;
  /** Called after a local edit, so sync can send it. */
  onEdit: () => void = () => {};
  private version = 0;
  private readonly fetchingPages = new Set<string>();
  private readonly listeners = new Set<() => void>();

  constructor(db: DB) {
    this.db = db;
  }

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  readonly snapshot = (): number => this.version;

  /** Reads everything again, after a load or a sync. */
  async reload(): Promise<void> {
    const tx = this.db.transaction(["subscriptions", "states", "articles", "fetchState"]);
    const [subscriptions, states, articles, fetchStates] = await Promise.all([
      tx.objectStore("subscriptions").getAll(),
      tx.objectStore("states").getAll(),
      tx.objectStore("articles").getAll(),
      tx.objectStore("fetchState").getAll(),
    ]);
    this.subscriptions = subscriptions.sort((a, b) => compare(a.sortKey, b.sortKey) || compare(a.id, b.id));
    this.states = new Map(states.map((state) => [state.key, state]));
    this.articles = articles.sort((a, b) => b.dateMs - a.dateMs || compare(a.key, b.key));
    this.fetchStates = new Map(fetchStates.map((state) => [state.subscriptionID, state]));
    this.loaded = true;
    this.changed();
  }

  isRead(key: string): boolean {
    return this.states.get(key)?.isRead ?? false;
  }

  unreadCount(subscriptionID: string): number {
    let count = 0;
    for (const article of this.articles) if (article.subscriptionID === subscriptionID && !this.isRead(article.key)) count++;
    return count;
  }

  isStarred(key: string): boolean {
    return this.states.get(key)?.isStarred ?? false;
  }

  /** Marks articles read or unread, starred or not. Synced: only states that change get a
   *  new modifiedAtMs. */
  async setState(keys: string[], edit: Partial<Pick<ArticleState, "isRead" | "isStarred">>, nowMs = Date.now()): Promise<void> {
    const changed: ArticleState[] = [];
    for (const key of keys) {
      const old = this.states.get(key) ?? { key, isRead: false, isStarred: false, modifiedAtMs: 0 };
      const next = { ...old, ...edit, modifiedAtMs: nowMs };
      if (next.isRead !== old.isRead || next.isStarred !== old.isStarred) changed.push(next);
    }
    if (changed.length === 0) return;
    const tx = this.db.transaction("states", "readwrite");
    await Promise.all([...changed.map((state) => tx.store.put(state)), tx.done]);
    for (const state of changed) this.states.set(state.key, state);
    this.changed();
    this.onEdit();
  }

  /** Renames a feed or moves it to another folder. Synced, if anything changed. */
  async editSubscription(id: string, edit: SubscriptionEdit, nowMs = Date.now()): Promise<void> {
    const tx = this.db.transaction("subscriptions", "readwrite");
    // From the database, as a sync may have changed the feed since the last reload.
    const old = await tx.store.get(id);
    const title = edit.title.trim() || old?.title;
    const folder = edit.folder?.trim() || undefined;
    if (old === undefined || title === undefined || (title === old.title && folder === old.folder)) return tx.done;
    const { folder: _, ...rest } = old;
    const next: Subscription = { ...rest, title, ...(folder ? { folder } : {}), modifiedAtMs: nowMs };
    await tx.store.put(next);
    await tx.done;
    this.subscriptions = this.subscriptions.map((sub) => (sub.id === id ? next : sub));
    this.changed();
    this.onEdit();
  }

  /** The site script for an article, if its site has one. */
  siteFor(article: Article): SiteInfo | undefined {
    return siteFor(article.link, this.subscriptions.find((s) => s.id === article.subscriptionID)?.feedURL);
  }

  /** Reads an article's page when it needs it, once: to pull the article out of it (feeds
   *  of teasers, Penny Arcade's comics) or for its site script's page hook (SMBC's red-button
   *  panel). `load` says what the page adds, or undefined if the article needs nothing from
   *  it. A failure is retried next time, and so is a page an older extractor read. */
  async loadPage(key: string, load: (article: Article, context: PageContext) => Promise<PageUpdate | undefined>, nowMs = Date.now()): Promise<void> {
    const article = this.articles.find((a) => a.key === key);
    // Articles stored before pageLoadedAtMs existed had read their page if they had bonus images.
    const outdated = article?.extractedHTML !== undefined && article.extractorVersion !== EXTRACTOR_VERSION;
    if (!article?.link || (article.pageLoadedAtMs !== undefined && !outdated) || article.bonusImages !== undefined || this.fetchingPages.has(key)) return;
    const subscription = this.subscriptions.find((s) => s.id === article.subscriptionID);
    const site = this.siteFor(article);
    // The feed's latest items, to tell a feed of teasers from one of whole posts.
    const recent = this.articles.filter((a) => a.subscriptionID === article.subscriptionID).slice(0, 20);
    this.fetchingPages.add(key);
    try {
      const loaded = await load(article, { cacheMode: subscription?.cacheMode ?? "automatic", site, recent });
      if (loaded === undefined) return;
      const update = { ...loaded, pageLoadedAtMs: nowMs, extractorVersion: EXTRACTOR_VERSION };
      const tx = this.db.transaction("articles", "readwrite");
      const stored = await tx.store.get(key);
      if (stored) await tx.store.put({ ...withoutExtract(stored), ...update });
      await tx.done;
      this.articles = this.articles.map((a) => (a.key === key ? { ...withoutExtract(a), ...update } : a));
      this.changed();
    } catch {
      // Offline, or the site is down: the feed's own content still shows.
    } finally {
      this.fetchingPages.delete(key);
    }
  }

  setSync(status: SyncStatus): void {
    this.sync = status;
    this.changed();
  }

  private changed(): void {
    this.version++;
    for (const listener of this.listeners) listener();
  }
}

/** The article without what an older extractor made of its page. */
function withoutExtract(article: Article): Article {
  const rest = { ...article };
  delete rest.extractedHTML;
  return rest;
}

const compare = (a: string, b: string): number => (a < b ? -1 : a > b ? 1 : 0);

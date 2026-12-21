import { type PageExtras, type SiteInfo, siteFor } from "../sites";
import type { DB } from "./db";
import type { Article, ArticleState, FetchState, Subscription } from "./model";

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

  readonly db: DB;
  /** Called after a local edit, so sync can send it. */
  onEdit: () => void = () => {};
  private version = 0;
  private readonly fetchingBonus = new Set<string>();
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

  /** The site script for an article, if its site has one. */
  siteFor(article: Article): SiteInfo | undefined {
    return siteFor(article.link, this.subscriptions.find((s) => s.id === article.subscriptionID)?.feedURL);
  }

  /** Runs the page hook of an article's site script, if it has one (SMBC's red-button
   *  panel), and keeps what it adds, so the page is fetched once. A failure is retried
   *  next time. */
  async loadBonusImages(key: string, fetchExtras: (site: SiteInfo, link: string) => Promise<PageExtras>): Promise<void> {
    const article = this.articles.find((a) => a.key === key);
    const site = article && this.siteFor(article);
    if (!article?.link || !site?.readsPage || article.bonusImages !== undefined || this.fetchingBonus.has(key)) return;
    this.fetchingBonus.add(key);
    try {
      const extras = await fetchExtras(site, article.link);
      const update = { bonusImages: extras.images, ...(extras.hidden ? {} : { bonusVisible: true as const }) };
      const tx = this.db.transaction("articles", "readwrite");
      const stored = await tx.store.get(key);
      if (stored) await tx.store.put({ ...stored, ...update });
      await tx.done;
      this.articles = this.articles.map((a) => (a.key === key ? { ...a, ...update } : a));
      this.changed();
    } catch {
      // Offline, or the site is down: the comic still shows, without its bonus.
    } finally {
      this.fetchingBonus.delete(key);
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

const compare = (a: string, b: string): number => (a < b ? -1 : a > b ? 1 : 0);

import type { PageImage } from "../sites";
import type { Enclosure } from "../feeds/types";

export type CacheMode = "automatic" | "feedContent" | "extractedArticle" | "fullPage";

/** A feed subscription. Synced: the fields are the relay record's (docs/sync-protocol.md). */
export interface Subscription {
  /** UUIDv5 of the feed URL, lower case. */
  id: string;
  feedURL: string;
  siteURL?: string;
  /** Empty until the first fetch fills it. */
  title: string;
  folder?: string;
  sortKey: string;
  /** A CacheMode; kept as sent, since a newer app may add modes. */
  cacheMode: string;
  addedAtMs: number;
  modifiedAtMs: number;
}

/** Read and starred state for one article. Synced. */
export interface ArticleState {
  /** `<subscription UUID>:<hash prefix>`. */
  key: string;
  isRead: boolean;
  isStarred: boolean;
  modifiedAtMs: number;
}

/** A feed item kept in this browser. Not synced: every client fetches feeds itself. */
export interface Article {
  /** `<subscription UUID>:<hash prefix>`, the same as on iOS (see articleKey). */
  key: string;
  subscriptionID: string;
  guid?: string;
  title: string;
  link?: string;
  author?: string;
  /** Published, else updated, else when first seen. */
  dateMs: number;
  summaryHTML?: string;
  contentHTML?: string;
  enclosures: Enclosure[];
  firstSeenAtMs: number;
  /** Images from the article's page that the feed leaves out, from its site script's
   *  page hook (SMBC's bonus panel). Unset until the page has been fetched. */
  bonusImages?: PageImage[];
  /** Set when the site shows those images in the article rather than behind a button. */
  bonusVisible?: true;
  /** The article pulled out of its page, for feeds that carry only a teaser (Penny
   *  Arcade's comics are just a title). Shown in place of the feed's content. */
  extractedHTML?: string;
  /** The EXTRACTOR_VERSION that read the page. */
  extractorVersion?: number;
  /** When the article's page was read, so it is read once. */
  pageLoadedAtMs?: number;
}

/** Per-feed fetch bookkeeping in this browser. */
export interface FetchState {
  subscriptionID: string;
  /** The feed URL the rest is about. If the feed has another now, none of it applies. */
  url?: string;
  etag?: string;
  lastModified?: string;
  lastFetchedAtMs?: number;
  lastError?: string;
}

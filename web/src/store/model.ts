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

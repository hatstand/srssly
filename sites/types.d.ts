// The contract between site scripts (sites.js) and the apps that run them:
// every host implements exactly this. conformance.json holds cases every
// host's tests run, so the hosts can't drift from it.

/** How to keep a site's articles offline; see rust/srssly-content's CacheMode. */
export type CacheMode = "feedContent" | "extractedArticle" | "fullPage";

/** An image on an article's page. */
export interface PageImage {
  url: string;
  alt?: string;
  /** Hover text on comics such as xkcd. */
  title?: string;
}

/** An article's fetched page, as the app offers it to a site script. Each
 *  call is answered by the shared Rust code (rust/srssly-content), so the
 *  answers are the same on every platform. Async, because some engines
 *  (Android's sandboxed JavaScriptEngine) can only answer by message. */
export interface Page {
  /** The page's final URL, after redirects. */
  readonly url: string;
  /** The images the CSS selector matches, in page order, URLs resolved. */
  images(selector: string): Promise<PageImage[]>;
}

/** What a site's page hook adds to an article. */
export interface PageExtras {
  /** Images the feed leaves out. Those already in the article are skipped. */
  images: PageImage[];
  /** Whether they start hidden behind a button, like SMBC's red button. */
  hidden: boolean;
}

/** Special handling for one site. */
export interface Site {
  name: string;
  /** Hosts without `www.`; subdomains match too. */
  hosts: string[];
  /** Overrides cache-mode detection; the subscription's own setting still wins. */
  cacheMode?: CacheMode;
  /** Whether image title text is part of the content (hover text), shown as a
   *  caption since touch screens can't hover. */
  showsImageTitles?: boolean;
  /** Whether the site sends real pages with an error status (SMBC: 500). */
  pagesHaveErrorStatus?: boolean;
  /** Reads each article's page for what the feed leaves out. Having it means
   *  the page is fetched for every article, even when the feed is enough. */
  pageExtras?(page: Page): Promise<PageExtras>;
}

/** A site's settings, as plain data an app can copy across an engine bridge. */
export interface SiteInfo {
  name: string;
  cacheMode?: CacheMode;
  showsImageTitles: boolean;
  pagesHaveErrorStatus: boolean;
  /** Whether `pageExtras` should be called with each article's page. */
  readsPage: boolean;
}

/** What sites.js puts on `globalThis.srsslySites`. */
export interface Sites {
  /** The version of this contract the script was written for. An app skips
   *  a script newer than it knows (once scripts can come from the relay).
   *  Raise it when a change would break older apps; prefer additive changes. */
  readonly apiVersion: number;
  /** The site for an article: by its link's host, else its feed's (for feeds
   *  served from FeedBurner and the like). Hosts as the URL gives them. */
  siteFor(articleHost: string | undefined, feedHost: string | undefined): SiteInfo | undefined;
  /** Runs the named site's page hook. Nothing to add if it has none. */
  pageExtras(siteName: string, page: Page): Promise<PageExtras>;
}

declare global {
  var srsslySites: Sites;
}

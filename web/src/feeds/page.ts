import { type Content, loadContent } from "../content";
import type { RelayClient } from "../relay/client";
import { type Page, type PageImage, pageExtras } from "../sites";
import type { PageContext } from "../store/library";
import type { Article } from "../store/model";
import { FetchError, fetchViaRelay } from "./fetch";

/** An article's page, fetched through the relay. */
export interface FetchedPage {
  html: string;
  /** After redirects. */
  url: string;
}

/** Fetches an article's page. With `acceptsErrorStatus` (SMBC sends real pages as 500s),
 *  an error page's body is read as the page. */
export async function fetchPage(relay: RelayClient, link: string, acceptsErrorStatus: boolean): Promise<FetchedPage> {
  try {
    const result = await fetchViaRelay(relay, link);
    if (result.status !== "ok") throw new Error("Unexpected 304 for an unconditional fetch");
    return { html: result.text, url: result.finalURL };
  } catch (error) {
    if (acceptsErrorStatus && error instanceof FetchError) return { html: error.body, url: link };
    throw error;
  }
}

/** A fetched page as site scripts see it, answered by the shared Rust code. */
export function scriptPage(content: Content, page: FetchedPage): Page {
  return {
    url: page.url,
    images: async (selector) =>
      content.matchingImages(page.html, page.url, selector).map((image) => {
        const { url, alt, title } = image;
        image.free();
        return { url, ...(alt ? { alt } : {}), ...(title ? { title } : {}) };
      }),
  };
}

/** What an article's page adds to it. */
export interface PageUpdate {
  extractedHTML?: string;
  bonusImages?: PageImage[];
  bonusVisible?: true;
}

/** Reads an article's page if it needs it, as iOS does when it keeps articles offline: the
 *  article is pulled out of the page when the subscription, the site script or the feed's
 *  teasers say so, and the site's page hook adds what the feed leaves out. Undefined when
 *  the feed's content is enough. */
export async function loadArticlePage(relay: RelayClient, article: Article, context: PageContext): Promise<PageUpdate | undefined> {
  const { site } = context;
  if (!article.link || (context.cacheMode === "feedContent" && !site?.readsPage)) return undefined;
  const content = await loadContent();
  const detector = new content.CacheModeDetector();
  for (const a of context.recent) {
    detector.add(a.link, a.contentHTML ?? a.summaryHTML, a.enclosures.some((e) => e.mimeType?.startsWith("image/")));
  }
  const mode = content.effectiveCacheMode(context.cacheMode, site?.cacheMode, detector.detect());
  detector.free();
  // Whole pages aren't kept on the web; their article is the nearest thing.
  const extract = mode === "extractedArticle" || mode === "fullPage";
  if (!extract && !site?.readsPage) return undefined;

  const page = await fetchPage(relay, article.link, site?.pagesHaveErrorStatus ?? false);
  const update: PageUpdate = {};
  if (extract) {
    const picturesFirst = content.isPicturePost(article.contentHTML ?? article.summaryHTML);
    const found = content.extractArticle(page.html, page.url, picturesFirst);
    if (found) update.extractedHTML = found.html;
    found?.free();
  }
  if (site?.readsPage) {
    const extras = await pageExtras(site.name, scriptPage(content, page));
    update.bonusImages = extras.images;
    if (!extras.hidden) update.bonusVisible = true;
  }
  return update;
}

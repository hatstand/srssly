import { type Content, loadContent } from "../content";
import type { RelayClient } from "../relay/client";
import { type Page, type PageExtras, type SiteInfo, pageExtras } from "../sites";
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

/** Fetches an article's page and runs its site's page hook on it. */
export async function fetchPageExtras(relay: RelayClient, site: SiteInfo, link: string): Promise<PageExtras> {
  const [content, page] = await Promise.all([loadContent(), fetchPage(relay, link, site.pagesHaveErrorStatus)]);
  return pageExtras(site.name, scriptPage(content, page));
}

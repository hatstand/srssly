import type { RelayClient } from "../relay/client";
import { fetchViaRelay, FetchError } from "./fetch";
import { hostOf, resolveURL } from "./url";

/** An image found on an article's page that its feed leaves out. */
export interface PageImage {
  url: string;
  alt?: string;
  title?: string;
}

/** Special handling for one site, as SiteRules.swift on iOS. */
export interface SiteRule {
  /** Hosts without `www.`; subdomains match too. */
  hosts: string[];
  /** CSS selectors for page images the feed leaves out, shown behind a button. */
  bonusImageSelectors: string[];
  /** The site sends real pages with an error status (SMBC: 500), so read them anyway. */
  pagesHaveErrorStatus: boolean;
}

const RULES: SiteRule[] = [
  // The red-button bonus panel is a hidden image under #aftercomic that the feed never
  // includes. Every page comes with HTTP 500.
  { hosts: ["smbc-comics.com"], bonusImageSelectors: ["#aftercomic img"], pagesHaveErrorStatus: true },
];

/** The rule for an article's link, if a site needs one. */
export function siteRule(link: string | undefined): SiteRule | undefined {
  const host = hostOf(link);
  if (host === undefined) return undefined;
  return RULES.find((rule) => rule.hosts.some((h) => host === h || host.endsWith(`.${h}`)));
}

/** The images on a page that match the selectors, in page order, with URLs resolved. */
export function pageImages(html: string, pageURL: string, selectors: string[]): PageImage[] {
  if (selectors.length === 0) return [];
  const doc = new DOMParser().parseFromString(html, "text/html");
  const seen = new Set<string>();
  const images: PageImage[] = [];
  for (const img of Array.from(doc.querySelectorAll(selectors.join(", ")))) {
    if (img.tagName !== "IMG") continue;
    const attr = (name: string) => img.getAttribute(name)?.trim() || undefined;
    const url = resolveURL(attr("src") ?? attr("data-src"), pageURL);
    if (url === undefined || seen.has(url)) continue;
    seen.add(url);
    const alt = attr("alt");
    const title = attr("title");
    images.push({ url, ...(alt ? { alt } : {}), ...(title ? { title } : {}) });
  }
  return images;
}

/** Fetches the article's page through the relay and picks out the rule's bonus images. */
export async function fetchBonusImages(relay: RelayClient, rule: SiteRule, link: string): Promise<PageImage[]> {
  let html: string;
  let pageURL = link;
  try {
    const result = await fetchViaRelay(relay, link);
    if (result.status !== "ok") return [];
    html = result.text;
    pageURL = result.finalURL;
  } catch (error) {
    if (!(rule.pagesHaveErrorStatus && error instanceof FetchError)) throw error;
    html = error.body;
  }
  return pageImages(html, pageURL, rule.bonusImageSelectors);
}

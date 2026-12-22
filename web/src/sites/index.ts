// The site scripts shared with iOS (sites/sites.js at the top of the repo),
// which set globalThis.srsslySites when imported.
import "../../../sites/sites.js";
import type { SiteInfo } from "../../../sites/types";
import { hostOf } from "../feeds/url";

export type { Page, PageExtras, PageImage, SiteInfo } from "../../../sites/types";

/** The site for an article: by its link, else by its feed's URL. */
export function siteFor(link: string | undefined, feedURL?: string): SiteInfo | undefined {
  return srsslySites.siteFor(hostOf(link), hostOf(feedURL));
}

/** Runs the site's page hook on an article's page. */
export const pageExtras: typeof srsslySites.pageExtras = (siteName, page) => srsslySites.pageExtras(siteName, page);

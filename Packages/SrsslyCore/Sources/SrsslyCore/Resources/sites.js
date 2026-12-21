// @ts-check
// Site scripts: special handling for sites where generic feed handling misses
// something people care about. One file, shared by the iOS app (run in
// JavaScriptCore), the web client and, later, Android, so every platform
// treats a site the same way. Plain JavaScript with no imports, so any engine
// can run it as it is; types are checked against types.d.ts.
//
// Heavy lifting (parsing pages, extracting articles) is the shared Rust code
// behind `Page`. Scripts only decide what to ask for.
//
// Running the file sets `globalThis.srsslySites`.
"use strict";

/** @type {import("./types").Site[]} */
const sites = [
  // Hover text is in the feed's <img title>.
  { name: "xkcd", hosts: ["xkcd.com"], showsImageTitles: true },
  {
    name: "SMBC",
    hosts: ["smbc-comics.com"],
    showsImageTitles: true,
    // Every page comes with HTTP 500.
    pagesHaveErrorStatus: true,
    // The comic and its hover text are on the page (#cc-comic); the
    // red-button bonus panel is a hidden image under #aftercomic that the
    // feed never includes.
    async pageExtras(page) {
      return { images: await page.images("#cc-comic, #aftercomic img"), hidden: true };
    },
  },
  // The feed mixes news posts with comics that are just a title, so
  // detection can't tell; the comic is pulled out of the page.
  { name: "Penny Arcade", hosts: ["penny-arcade.com"], cacheMode: "extractedArticle" },
  // Feeds that carry only a thumbnail or teaser of the comic.
  { name: "Looking For Group", hosts: ["lfg.co"], cacheMode: "fullPage" },
  { name: "Tapas", hosts: ["tapas.io", "tapastic.com"], cacheMode: "fullPage" },
  { name: "Photoshop Phriday", hosts: ["somethingawful.com"], cacheMode: "fullPage" },
];

/** @param {string | undefined} host */
function siteForHost(host) {
  if (!host) return undefined;
  const bare = host.toLowerCase().replace(/^www\./, "");
  return sites.find((site) => site.hosts.some((h) => bare === h || bare.endsWith("." + h)));
}

/** @type {import("./types").Sites} */
globalThis.srsslySites = {
  apiVersion: 1,

  siteFor(articleHost, feedHost) {
    const site = siteForHost(articleHost) ?? siteForHost(feedHost);
    if (!site) return undefined;
    return {
      name: site.name,
      ...(site.cacheMode ? { cacheMode: site.cacheMode } : {}),
      showsImageTitles: site.showsImageTitles ?? false,
      pagesHaveErrorStatus: site.pagesHaveErrorStatus ?? false,
      readsPage: site.pageExtras !== undefined,
    };
  },

  async pageExtras(siteName, page) {
    const site = sites.find((s) => s.name === siteName);
    return site?.pageExtras ? site.pageExtras(page) : { images: [], hidden: false };
  },
};

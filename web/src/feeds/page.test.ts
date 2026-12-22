// @vitest-environment node
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import conformance from "../../../sites/conformance.json";
import { loadContent } from "../content";
import { initSync } from "../content/pkg/srssly_content_wasm.js";
import type { SignedHeaders } from "../keys";
import { RelayClient, type RelaySigner } from "../relay/client";
import { siteFor } from "../sites";
import type { Article } from "../store/model";
import { fetchPage, loadArticlePage, scriptPage } from "./page";

// Node can't fetch the .wasm by URL as the browser does, so hand it the bytes.
initSync({ module: readFileSync(new URL("../content/pkg/srssly_content_wasm_bg.wasm", import.meta.url)) });

const fixture = (name: string) => readFileSync(new URL(`../../../sites/fixtures/${name}`, import.meta.url), "utf8");
const mustache = fixture("smbc-mustache.html");
const link = "https://www.smbc-comics.com/comic/mustache";

const signer: RelaySigner = {
  signRequest: () => ({ account: "a", time: "1", nonce: "n", signature: "s", free() {} }) as unknown as SignedHeaders,
};
const relayAnswering = (status: number, body: string) =>
  new RelayClient("https://relay.test", signer, async () =>
    new Response(body, { status, headers: { "Srssly-Upstream-Status": String(status) } }),
  );

describe("site scripts on the web", () => {
  it.each(conformance.pageExtras)("give the conformance cases' page extras: $site", async (c) => {
    const page = scriptPage(await loadContent(), { html: fixture(c.page), url: c.pageURL });
    expect(await srsslySites.pageExtras(c.site, page)).toEqual(c.expect);
  });
});

describe("fetchPage", () => {
  it("reads SMBC's page although the site answers 500", async () => {
    expect((await fetchPage(relayAnswering(500, mustache), link, true)).html).toBe(mustache);
  });

  it("still fails on error statuses from sites that don't do that", async () => {
    await expect(fetchPage(relayAnswering(500, mustache), link, false)).rejects.toThrow("HTTP 500");
  });
});

describe("loadArticlePage", () => {
  const pennyArcade = readFileSync(
    new URL("../../../rust/srssly-content/tests/fixtures/pennyarcade-comic-victor-von-dumb.html", import.meta.url),
    "utf8",
  );
  const comic: Article = {
    key: "pa",
    subscriptionID: "s",
    title: "Victor Von Dumb",
    link: "https://www.penny-arcade.com/comic/2026/11/27/victor-von-dumb",
    summaryHTML: "New Comic: Victor Von Dumb",
    dateMs: 1,
    enclosures: [],
    firstSeenAtMs: 1,
  };
  const post = (n: number, html: string): Article => ({ ...comic, key: `p${n}`, link: `https://blog.test/${n}`, summaryHTML: html });
  const whole = post(1, `<p>${"A whole post, with plenty to read. ".repeat(20)}</p>`);
  const pages: string[] = [];
  const relay = (body: string) =>
    new RelayClient("https://relay.test", signer, async (input) => {
      pages.push(new URL(String(input)).searchParams.get("url")!);
      return new Response(body, { status: 200, headers: { "Srssly-Upstream-Status": "200" } });
    });

  it("pulls Penny Arcade's comic out of its page, as its site script says", async () => {
    const update = await loadArticlePage(relay(pennyArcade), comic, { cacheMode: "automatic", site: siteFor(comic.link), recent: [whole] });
    expect(update?.extractedHTML).toContain("https://assets.penny-arcade.com/comics/panels/20261127-L8U35n9m-p1@2x.jpg");
    expect(update?.extractedHTML).not.toContain("Disney");
    expect(update?.bonusImages).toBeUndefined();
  });

  it("extracts teasers when the feed is mostly teasers, and leaves whole posts alone", async () => {
    pages.length = 0;
    const page = `<html><body><article><p>${"The whole story, at last, in full. ".repeat(12)}</p></article></body></html>`;
    const teasers = [post(2, "Read more…"), post(3, "Read more…"), whole];
    const extracted = await loadArticlePage(relay(page), teasers[0]!, { cacheMode: "automatic", site: undefined, recent: teasers });
    expect(extracted?.extractedHTML).toContain("The whole story");
    expect(await loadArticlePage(relay(page), whole, { cacheMode: "automatic", site: undefined, recent: [whole] })).toBeUndefined();
    expect(await loadArticlePage(relay(page), teasers[0]!, { cacheMode: "feedContent", site: undefined, recent: teasers })).toBeUndefined();
    expect(pages).toEqual(["https://blog.test/2"]);
  });

  it("runs SMBC's page hook on its page, which comes as a 500", async () => {
    const smbc = { ...comic, link, summaryHTML: '<img src="https://www.smbc-comics.com/comics/1.webp">' };
    const update = await loadArticlePage(relayAnswering(500, mustache), smbc, { cacheMode: "automatic", site: siteFor(link), recent: [smbc] });
    expect(update?.bonusImages?.map((i) => i.url)).toContain("https://www.smbc-comics.com/comics/179573264820261128after.webp");
    expect(update?.bonusVisible).toBeUndefined();
    expect(update?.extractedHTML).toBeUndefined();
  });
});

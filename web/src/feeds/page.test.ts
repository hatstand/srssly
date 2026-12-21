// @vitest-environment node
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import conformance from "../../../sites/conformance.json";
import { loadContent } from "../content";
import { initSync } from "../content/pkg/srssly_content_wasm.js";
import type { SignedHeaders } from "../keys";
import { RelayClient, type RelaySigner } from "../relay/client";
import { siteFor } from "../sites";
import { fetchPage, fetchPageExtras, scriptPage } from "./page";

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

describe("fetchPageExtras", () => {
  it("fetches SMBC's page and hides its bonus panel", async () => {
    const extras = await fetchPageExtras(relayAnswering(500, mustache), siteFor(link)!, link);
    expect(extras.hidden).toBe(true);
    expect(extras.images.map((i) => i.url)).toContain("https://www.smbc-comics.com/comics/179573264820261128after.webp");
  });
});

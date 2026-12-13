import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import type { SignedHeaders } from "../keys";
import { RelayClient, type RelaySigner } from "../relay/client";
import { fetchBonusImages, pageImages, siteRule } from "./siteRules";

/** A real SMBC page, saved 2026-11-28 for the iOS tests; the site served it as a 500. */
const mustache = readFileSync(
  join(import.meta.dirname, "../../../Packages/SrsslyCore/Tests/SrsslyStoreTests/Fixtures/SMBC/mustache.html"),
  "utf8",
);
const bonus = { url: "https://www.smbc-comics.com/comics/179573264820261128after.webp" };

const signer: RelaySigner = {
  signRequest: () => ({ account: "a", time: "1", nonce: "n", signature: "s", free() {} }) as unknown as SignedHeaders,
};
const relayAnswering = (status: number, body: string) =>
  new RelayClient("https://relay.test", signer, async () =>
    new Response(body, { status, headers: { "Srssly-Upstream-Status": String(status) } }),
  );

describe("siteRule", () => {
  it("matches SMBC with or without www, and nothing else", () => {
    expect(siteRule("https://www.smbc-comics.com/comic/mustache")?.bonusImageSelectors).toEqual(["#aftercomic img"]);
    expect(siteRule("https://smbc-comics.com/comic/mustache")).toBeDefined();
    expect(siteRule("https://xkcd.com/1/")).toBeUndefined();
    expect(siteRule(undefined)).toBeUndefined();
  });
});

describe("pageImages", () => {
  it("finds SMBC's hidden bonus panel on a real page", () => {
    expect(pageImages(mustache, "https://www.smbc-comics.com/comic/mustache", ["#aftercomic img"])).toEqual([bonus]);
  });

  it("resolves relative URLs, keeps alt and title text, and skips repeats and non-images", () => {
    const html = '<div id="x"><img src="/a.png" alt=" A " title="T"><img src="/a.png"><p></p><img data-src="b.png"></div>';
    expect(pageImages(html, "https://site.test/c/1", ["#x img", "#x p"])).toEqual([
      { url: "https://site.test/a.png", alt: "A", title: "T" },
      { url: "https://site.test/c/b.png" },
    ]);
  });
});

describe("fetchBonusImages", () => {
  const rule = siteRule("https://www.smbc-comics.com/")!;

  it("reads SMBC's page although the site answers 500", async () => {
    const images = await fetchBonusImages(relayAnswering(500, mustache), rule, "https://www.smbc-comics.com/comic/mustache");
    expect(images).toEqual([bonus]);
  });

  it("still fails on error statuses from sites that don't do that", async () => {
    const strict = { ...rule, pagesHaveErrorStatus: false };
    await expect(fetchBonusImages(relayAnswering(500, mustache), strict, "https://www.smbc-comics.com/comic/mustache")).rejects.toThrow("HTTP 500");
  });
});

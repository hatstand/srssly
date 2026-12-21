// @vitest-environment node
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  CacheModeDetector,
  effectiveCacheMode,
  extractArticle,
  initSync,
  isPicturePost,
  matchingImages,
} from "./pkg/srssly_content_wasm.js";

// Node can't fetch the .wasm by URL as the browser does, so hand it the bytes.
initSync({ module: readFileSync(new URL("./pkg/srssly_content_wasm_bg.wasm", import.meta.url)) });

const fixture = (name: string) =>
  readFileSync(new URL(`../../../rust/srssly-content/tests/fixtures/${name}`, import.meta.url), "utf8");

describe("per-feed logic from Rust", () => {
  it("pulls Penny Arcade's panels out of its page", () => {
    const page = fixture("pennyarcade-comic-victor-von-dumb.html");
    const article = extractArticle(page, "https://www.penny-arcade.com/comic/2026/11/27/victor-von-dumb", isPicturePost("New Comic: Victor Von Dumb"));
    expect(article?.html).toContain("https://assets.penny-arcade.com/comics/panels/20261127-L8U35n9m-p1@2x.jpg");
    expect(article?.html).not.toContain("Disney");
  });

  it("gives nothing for pages without an article or a bad URL", () => {
    expect(extractArticle("<div>Loading…</div>", "https://example.org/", false)).toBeUndefined();
    expect(extractArticle("<p>hi</p>", "not a url", false)).toBeUndefined();
  });

  it("finds the images a selector matches", () => {
    const images = matchingImages(`<div id="a"><img src="/x.png" title="Hover"></div>`, "https://example.org/p", "#a img");
    expect(images.map((i) => [i.url, i.title])).toEqual([["https://example.org/x.png", "Hover"]]);
  });

  it("detects teaser feeds and picks the mode to use", () => {
    const detector = new CacheModeDetector();
    detector.add("https://example.org/1", "Read more…", false);
    detector.add("https://example.org/2", undefined, false);
    expect(detector.detect()).toBe("extractedArticle");
    expect(effectiveCacheMode("automatic", "fullPage", "feedContent")).toBe("fullPage");
    expect(effectiveCacheMode("feedContent", "fullPage", "extractedArticle")).toBe("feedContent");
    expect(effectiveCacheMode("someNewMode", undefined, "feedContent")).toBe("feedContent");
  });
});

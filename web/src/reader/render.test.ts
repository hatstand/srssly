import { describe, expect, it } from "vitest";
import type { Article } from "../store/model";
import { renderArticle } from "./render";

const article = (contentHTML: string, extra: Partial<Article> = {}): Article => ({
  key: "k", subscriptionID: "s", title: "t", dateMs: 0, enclosures: [], firstSeenAtMs: 0,
  link: "https://example.com/posts/1", contentHTML, ...extra,
});

describe("renderArticle", () => {
  it("removes scripts, handlers, styles and frames", () => {
    const html = renderArticle(article(
      '<p style="color:red" onclick="x()">Hi<script>alert(1)</script></p><iframe src="https://e.vil"></iframe><style>p{}</style>',
    ));
    expect(html).toBe("<p>Hi</p>");
  });

  it("resolves links and images, opening links in a new tab and loading images over https", () => {
    const html = renderArticle(article('<a href="/about">a</a><a href="javascript:x()">b</a><img src="http://cdn.test/1.png" srcset="x 2x">'));
    expect(html).toContain('<a href="https://example.com/about" target="_blank" rel="noopener noreferrer">a</a>');
    expect(html).toContain("<a>b</a>");
    expect(html).toContain('<img src="https://cdn.test/1.png" loading="lazy" decoding="async" referrerpolicy="no-referrer">');
  });

  it("captions image title text on xkcd and SMBC only", () => {
    const img = '<img src="https://imgs.xkcd.com/c.png" title="The joke">';
    expect(renderArticle(article(img, { link: "https://xkcd.com/3000/" }))).toContain('<p class="srssly-hover-text">The joke</p>');
    expect(renderArticle(article(img))).not.toContain("srssly-hover-text");
  });

  it("adds image enclosures the content leaves out", () => {
    const enclosures = [
      { url: "https://cdn.test/1.png", mimeType: "image/png" },
      { url: "https://cdn.test/2.jpg", mimeType: "image/jpeg" },
      { url: "https://cdn.test/a.mp3", mimeType: "audio/mpeg" },
    ];
    const html = renderArticle(article('<img src="https://cdn.test/1.png">', { enclosures }));
    expect(html.match(/<img/g)).toHaveLength(2);
    expect(html).toContain('src="https://cdn.test/2.jpg"');
    expect(html).not.toContain("a.mp3");
  });

  it("falls back to the summary", () => {
    const { contentHTML: _, ...summaryOnly } = article("");
    expect(renderArticle({ ...summaryOnly, summaryHTML: "<b>s</b>" })).toBe("<b>s</b>");
  });
});

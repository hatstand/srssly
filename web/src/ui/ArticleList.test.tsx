import { renderToString } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { DB } from "../store/db";
import { Library } from "../store/library";
import type { Article } from "../store/model";
import { ArticleList, formatDate, snippet } from "./ArticleList";
import { articlesFor, sourceTitle } from "./selection";

const article = (key: string, subscriptionID: string, extra: Partial<Article> = {}): Article => ({
  key, subscriptionID, title: `Title ${key}`, dateMs: 0, enclosures: [], firstSeenAtMs: 0, ...extra,
});
const state = (key: string, isRead: boolean, isStarred: boolean) => [key, { key, isRead, isStarred, modifiedAtMs: 0 }] as const;
const library = Object.assign(new Library({} as DB), {
  subscriptions: [{ id: "a", feedURL: "https://a.test/", title: "xkcd", sortKey: "n", cacheMode: "automatic", addedAtMs: 0, modifiedAtMs: 0 }],
  articles: [article("a:1", "a"), article("a:2", "a"), article("b:1", "b")],
  states: new Map([state("a:1", true, true), state("b:1", false, true)]),
});

describe("sources", () => {
  it("picks unread, starred or one feed's articles", () => {
    expect(articlesFor(library, { kind: "unread" }).map((a) => a.key)).toEqual(["a:2", "b:1"]);
    expect(articlesFor(library, { kind: "starred" }).map((a) => a.key)).toEqual(["a:1", "b:1"]);
    expect(articlesFor(library, { kind: "feed", id: "a" }).map((a) => a.key)).toEqual(["a:1", "a:2"]);
    expect(sourceTitle(library, { kind: "feed", id: "a" })).toBe("xkcd");
  });
});

describe("ArticleList", () => {
  it("shows each article's feed, star, title and a plain-text snippet, read ones dimmed", () => {
    const html = renderToString(
      <ArticleList library={library} title="xkcd" articles={articlesFor(library, { kind: "feed", id: "a" })} selected="a:2" onSelect={() => {}} />,
    );
    expect(html).toMatch(/class="row read"><span class="meta"><span class="feed">xkcd<\/span><span class="star">★<\/span>/);
    expect(html).toContain('class="row selected"');
    expect(html).toContain("Title a:2");
  });

  it("strips markup from snippets without running it", () => {
    const html = '<p>Hello <b>there</b></p>\n<img src="x" onerror="globalThis.ran = true">  world';
    expect(snippet(article("k", "a", { summaryHTML: html }))).toBe("Hello there world");
    expect((globalThis as { ran?: boolean }).ran).toBeUndefined();
  });

  it("shows the time for today and the date otherwise", () => {
    const now = new Date(2026, 11, 10, 15, 0);
    expect(formatDate(new Date(2026, 11, 10, 9, 5).getTime(), now)).toMatch(/9:05/);
    expect(formatDate(new Date(2026, 10, 3).getTime(), now)).toMatch(/Nov/);
  });
});

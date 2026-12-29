// @vitest-environment node
import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import { articlesFor } from "../ui/selection";
import { openLibraryDB } from "./db";
import { Library, type PageContext } from "./library";
import type { Article } from "./model";

describe("Library.setState", () => {
  it("stores changed states with a new modifiedAtMs, and tells sync", async () => {
    const library = new Library(await openLibraryDB("library-1"));
    await library.db.put("states", { key: "a", isRead: true, isStarred: false, modifiedAtMs: 1 });
    await library.reload();
    let edits = 0;
    library.onEdit = () => edits++;
    await library.setState(["a", "b"], { isRead: true }, 50);
    expect(await library.db.getAll("states")).toEqual([
      { key: "a", isRead: true, isStarred: false, modifiedAtMs: 1 },
      { key: "b", isRead: true, isStarred: false, modifiedAtMs: 50 },
    ]);
    expect(edits).toBe(1);
    await library.setState(["a"], { isRead: true }, 60);
    expect(edits).toBe(1);
    await library.setState(["a"], { isStarred: true }, 70);
    expect(library.states.get("a")).toEqual({ key: "a", isRead: true, isStarred: true, modifiedAtMs: 70 });
    expect(library.isStarred("a")).toBe(true);
  });

  it("keeps articles read under the reader in the unread list", async () => {
    const library = new Library(await openLibraryDB("library-2"));
    library.articles = [
      { key: "a", subscriptionID: "s", title: "A", dateMs: 2, enclosures: [], firstSeenAtMs: 0 },
      { key: "b", subscriptionID: "s", title: "B", dateMs: 1, enclosures: [], firstSeenAtMs: 0 },
    ];
    await library.setState(["a", "b"], { isRead: true });
    expect(articlesFor(library, { kind: "unread" })).toEqual([]);
    expect(articlesFor(library, { kind: "unread" }, new Set(["b"])).map((a) => a.key)).toEqual(["b"]);
  });
});

describe("Library.editSubscription", () => {
  const sub = { id: "s", feedURL: "https://s.test/feed", title: "Old", folder: "Comics", sortKey: "n", cacheMode: "automatic", addedAtMs: 1, modifiedAtMs: 1 };
  async function library(name: string) {
    const library = new Library(await openLibraryDB(name));
    await library.db.put("subscriptions", sub);
    await library.reload();
    let edits = 0;
    library.onEdit = () => edits++;
    return { library, edits: () => edits };
  }

  it("renames and moves a feed, and tells sync", async () => {
    const { library: lib, edits } = await library("edit-1");
    await lib.editSubscription("s", { title: " New ", folder: " News " }, 50);
    const expected = { ...sub, title: "New", folder: "News", modifiedAtMs: 50 };
    expect(await lib.db.get("subscriptions", "s")).toEqual(expected);
    expect(lib.subscriptions).toEqual([expected]);
    expect(edits()).toBe(1);
  });

  it("leaves the folder out when there's none, and keeps the name when it's blank", async () => {
    const { library: lib } = await library("edit-2");
    await lib.editSubscription("s", { title: " ", folder: undefined }, 50);
    const { folder: _, ...rest } = sub;
    expect(await lib.db.get("subscriptions", "s")).toEqual({ ...rest, modifiedAtMs: 50 });
    expect(lib.subscriptions[0]).not.toHaveProperty("folder");
  });

  it("does nothing when nothing changed or the feed is gone", async () => {
    const { library: lib, edits } = await library("edit-3");
    await lib.editSubscription("s", { title: "Old", folder: "Comics" }, 50);
    await lib.editSubscription("gone", { title: "New", folder: undefined }, 50);
    expect(await lib.db.getAll("subscriptions")).toEqual([sub]);
    expect(edits()).toBe(0);
  });
});

describe("Library.loadPage", () => {
  const smbc = { key: "a", subscriptionID: "s", title: "A", dateMs: 1, enclosures: [], firstSeenAtMs: 0, link: "https://www.smbc-comics.com/comic/a" };
  const bonus = [{ url: "https://www.smbc-comics.com/comics/aafter.webp" }];

  it("reads an article's page once and keeps what it adds", async () => {
    const library = new Library(await openLibraryDB("library-bonus-1"));
    await library.db.put("articles", smbc);
    await library.reload();
    const links: string[] = [];
    const contexts: PageContext[] = [];
    const load = async (article: Article, context: PageContext) => {
      links.push(article.link!);
      contexts.push(context);
      return { bonusImages: bonus, extractedHTML: "<p>Page</p>" };
    };
    await Promise.all([library.loadPage("a", load, 5), library.loadPage("a", load, 5)]);
    await library.loadPage("a", load, 6);
    expect(links).toEqual(["https://www.smbc-comics.com/comic/a"]);
    expect(contexts[0]?.site?.name).toBe("SMBC");
    expect(contexts[0]?.recent.map((a) => a.key)).toEqual(["a"]);
    const kept = { bonusImages: bonus, extractedHTML: "<p>Page</p>", pageLoadedAtMs: 5 };
    expect(library.articles[0]).toMatchObject(kept);
    expect(await library.db.get("articles", "a")).toMatchObject(kept);
  });

  it("reads a page again when an older extractor read it", async () => {
    const library = new Library(await openLibraryDB("library-extractor"));
    const old = { ...smbc, link: "https://www.phoronix.com/news/a", extractedHTML: "<p>Bio</p>", pageLoadedAtMs: 1 };
    await library.db.put("articles", old);
    await library.db.put("articles", { ...old, key: "b" });
    await library.reload();
    let calls = 0;
    const load = async () => (calls++, { extractedHTML: "<p>Article</p>" });
    await library.loadPage("a", load);
    await library.loadPage("a", load);
    expect(calls).toBe(1);
    expect((await library.db.get("articles", "a"))?.extractedHTML).toBe("<p>Article</p>");
    await library.loadPage("b", async () => Promise.reject(new Error("offline")));
    expect(library.articles.find((a) => a.key === "b")?.extractedHTML).toBe("<p>Bio</p>");
    await library.loadPage("b", async () => ({}));
    expect(library.articles.find((a) => a.key === "b")).not.toHaveProperty("extractedHTML");
    expect(await library.db.get("articles", "b")).not.toHaveProperty("extractedHTML");
  });

  it("keeps nothing when the page isn't needed, and tries again after a failure", async () => {
    const library = new Library(await openLibraryDB("library-bonus-2"));
    await library.db.put("articles", smbc);
    await library.db.put("articles", { ...smbc, key: "b", link: "https://xkcd.com/1/" });
    await library.reload();
    let calls = 0;
    await library.loadPage("b", async () => (calls++, undefined));
    await library.loadPage("a", async () => (calls++, Promise.reject(new Error("offline"))));
    await library.loadPage("a", async () => (calls++, { bonusImages: [], bonusVisible: true }), 7);
    expect(calls).toBe(3);
    expect(await library.db.get("articles", "b")).not.toHaveProperty("pageLoadedAtMs");
    expect(await library.db.get("articles", "a")).toMatchObject({ bonusImages: [], bonusVisible: true, pageLoadedAtMs: 7 });
  });
});

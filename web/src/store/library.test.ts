// @vitest-environment node
import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import { articlesFor } from "../ui/selection";
import { openLibraryDB } from "./db";
import { Library } from "./library";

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

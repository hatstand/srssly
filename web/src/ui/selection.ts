import type { Library } from "../store/library";
import type { Article } from "../store/model";

/** What the article list shows. */
export type Source = { kind: "unread" } | { kind: "starred" } | { kind: "feed"; id: string };

export const sameSource = (a: Source, b: Source): boolean =>
  a.kind === b.kind && (a.kind !== "feed" || (b.kind === "feed" && a.id === b.id));

/** The source's articles, newest first. A feed shows everything; the others only what
 *  they're named for, plus `kept`: articles read since the source was chosen stay put
 *  rather than vanish under the reader. */
export function articlesFor(library: Library, source: Source, kept: ReadonlySet<string> = new Set()): Article[] {
  switch (source.kind) {
    case "unread":
      return library.articles.filter((a) => !library.isRead(a.key) || kept.has(a.key));
    case "starred":
      return library.articles.filter((a) => library.isStarred(a.key) || kept.has(a.key));
    case "feed":
      return library.articles.filter((a) => a.subscriptionID === source.id);
  }
}

export function sourceTitle(library: Library, source: Source): string {
  if (source.kind === "unread") return "All unread";
  if (source.kind === "starred") return "Starred";
  const sub = library.subscriptions.find((s) => s.id === source.id);
  return sub?.title || sub?.feedURL || "";
}

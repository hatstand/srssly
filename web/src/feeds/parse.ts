import { parseFeedDate } from "./dates";
import { FeedError, type ParsedFeed, type ParsedItem } from "./types";
import { resolveURL } from "./url";

/**
 * Parses RSS 2.0, RSS 1.0 (RDF) and Atom with the browser's XML parser. A
 * port of FeedParser.swift: lenient, ignores unknown elements, resolves
 * relative links against the feed URL.
 */
const NS = {
  atom: "http://www.w3.org/2005/Atom",
  rdf: "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
  rss1: "http://purl.org/rss/1.0/",
  content: "http://purl.org/rss/1.0/modules/content/",
  dc: "http://purl.org/dc/elements/1.1/",
  media: "http://search.yahoo.com/mrss/",
} as const;

export function looksLikeHTML(text: string): boolean {
  const head = text.slice(0, 1024).replace(/^[\s﻿]+/, "").toLowerCase();
  return head.startsWith("<!doctype html") || head.startsWith("<html");
}

const nonEmpty = (s: string | null | undefined): string | undefined => {
  const t = s?.trim();
  return t ? t : undefined;
};

const is = (el: Element, name: string, ns: string | null): boolean =>
  el.localName === name && el.namespaceURI === ns;

function parseItem(el: Element, base: string | undefined): ParsedItem {
  const item: ParsedItem = { enclosures: [] };
  let guidIsPermaLink = true;
  const set = <K extends keyof ParsedItem>(key: K, value: ParsedItem[K] | undefined): void => {
    if (value !== undefined) item[key] = value;
  };

  for (const c of Array.from(el.children)) {
    const text = c.textContent;
    if (c.localName === "title" && c.namespaceURI !== NS.media) {
      set("title", nonEmpty(text));
    } else if (is(c, "link", null) || is(c, "link", NS.rss1)) {
      set("link", resolveURL(text, base) ?? item.link);
    } else if (is(c, "link", NS.atom)) {
      const rel = c.getAttribute("rel") ?? "alternate";
      if (rel === "alternate" && item.link === undefined) set("link", resolveURL(c.getAttribute("href"), base));
    } else if (is(c, "guid", null)) {
      guidIsPermaLink = c.getAttribute("isPermaLink")?.toLowerCase() !== "false";
      set("guid", nonEmpty(text));
    } else if (is(c, "id", NS.atom)) {
      set("guid", nonEmpty(text));
    } else if (is(c, "description", null) || is(c, "description", NS.rss1)) {
      set("summaryHTML", nonEmpty(text));
    } else if (is(c, "pubDate", null) || is(c, "published", NS.atom) || is(c, "issued", NS.atom)) {
      set("published", parseFeedDate(text) ?? item.published);
    } else if (is(c, "date", NS.dc)) {
      if (item.published === undefined) set("published", parseFeedDate(text));
    } else if (is(c, "updated", NS.atom) || is(c, "modified", NS.atom)) {
      set("updated", parseFeedDate(text));
    }
  }
  if (item.link === undefined && guidIsPermaLink && item.guid?.startsWith("http")) {
    set("link", resolveURL(item.guid, base));
  }
  return item;
}

export function parseFeed(text: string, url?: string): ParsedFeed {
  if (looksLikeHTML(text)) throw new FeedError({ kind: "htmlPage" });
  const doc = new DOMParser().parseFromString(text, "application/xml");
  const root = doc.documentElement;
  // Browsers report errors as a <parsererror> element: as the root when
  // nothing parsed, or inside the document when it broke part way through
  // (keep what parsed, like the Swift parser).
  if (!root || root.localName === "parsererror") {
    throw new FeedError({ kind: "malformed", message: nonEmpty(root?.textContent) ?? "unknown error" });
  }
  for (const err of Array.from(doc.getElementsByTagName("parsererror"))) err.remove();

  let feed: ParsedFeed;
  if (root.localName === "rss") feed = { format: "rss2", items: [] };
  else if (is(root, "RDF", NS.rdf)) feed = { format: "rss1", items: [] };
  else if (is(root, "feed", NS.atom)) feed = { format: "atom", items: [] };
  else if (root.localName.toLowerCase() === "html") throw new FeedError({ kind: "htmlPage" });
  else throw new FeedError({ kind: "unrecognizedFormat", rootElement: root.localName });

  const first = (key: "title" | "siteURL", value: string | undefined): void => {
    if (feed[key] === undefined && value !== undefined) feed[key] = value;
  };
  const walk = (parent: Element): void => {
    for (const c of Array.from(parent.children)) {
      const ns = c.namespaceURI;
      if (is(c, "item", null) || is(c, "item", NS.rss1) || is(c, "entry", NS.atom)) {
        feed.items.push(parseItem(c, url));
      } else if (is(c, "channel", null) || is(c, "channel", NS.rss1)) {
        walk(c);
      } else if (c.localName === "title" && (ns === null || ns === NS.rss1 || ns === NS.atom)) {
        first("title", nonEmpty(c.textContent));
      } else if (is(c, "link", null) || is(c, "link", NS.rss1)) {
        first("siteURL", resolveURL(c.textContent, url));
      } else if (is(c, "link", NS.atom) && (c.getAttribute("rel") ?? "alternate") === "alternate") {
        first("siteURL", resolveURL(c.getAttribute("href"), url));
      }
    }
  };
  walk(root);
  return feed;
}

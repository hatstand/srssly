import { parseFeedDate } from "./dates";
import { type Enclosure, FeedError, type ParsedFeed, type ParsedItem } from "./types";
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

/** Inner XML of an Atom `type="xhtml"` element, kept as HTML. */
function innerXML(el: Element): string {
  const serializer = new XMLSerializer();
  return Array.from(el.childNodes)
    .map((n) => serializer.serializeToString(n))
    .join("")
    .replace(/ xmlns="http:\/\/www\.w3\.org\/1999\/xhtml"/g, "");
}

function contentOf(el: Element): string | undefined {
  return el.getAttribute("type") === "xhtml" ? nonEmpty(innerXML(el)) : nonEmpty(el.textContent);
}

function enclosure(el: Element, base: string | undefined): Enclosure | undefined {
  const url = resolveURL(el.getAttribute("url"), base);
  if (!url) return undefined;
  const length = Number(el.getAttribute("length") ?? el.getAttribute("fileSize"));
  const mimeType = el.getAttribute("type");
  return {
    url,
    ...(mimeType ? { mimeType } : {}),
    ...(Number.isFinite(length) && length > 0 ? { length } : {}),
  };
}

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
    } else if (is(c, "summary", NS.atom)) {
      set("summaryHTML", contentOf(c));
    } else if (is(c, "encoded", NS.content)) {
      set("contentHTML", nonEmpty(text));
    } else if (is(c, "content", NS.atom)) {
      set("contentHTML", contentOf(c));
    } else if (is(c, "pubDate", null) || is(c, "published", NS.atom) || is(c, "issued", NS.atom)) {
      set("published", parseFeedDate(text) ?? item.published);
    } else if (is(c, "date", NS.dc)) {
      if (item.published === undefined) set("published", parseFeedDate(text));
    } else if (is(c, "updated", NS.atom) || is(c, "modified", NS.atom)) {
      set("updated", parseFeedDate(text));
    } else if (is(c, "creator", NS.dc) || is(c, "author", null)) {
      if (item.author === undefined) set("author", nonEmpty(text));
    } else if (is(c, "author", NS.atom)) {
      const name = Array.from(c.children).find((n) => is(n, "name", NS.atom));
      if (item.author === undefined) set("author", nonEmpty(name?.textContent));
    } else if (is(c, "enclosure", null) || is(c, "content", NS.media)) {
      const e = enclosure(c, base);
      if (e) item.enclosures.push(e);
    } else if (is(c, "group", NS.media)) {
      for (const m of Array.from(c.children)) {
        const e = is(m, "content", NS.media) ? enclosure(m, base) : undefined;
        if (e) item.enclosures.push(e);
      }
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

const FEED_TYPES = new Set([
  "application/rss+xml",
  "application/atom+xml",
  "application/rdf+xml",
  "application/feed+json",
  "application/json",
  "text/xml",
  "application/xml",
]);

/** Feeds a web page advertises with `<link rel="alternate" type="…">`, resolved. */
export function discoverFeeds(html: string, baseURL: string): string[] {
  const doc = new DOMParser().parseFromString(html, "text/html");
  const found: string[] = [];
  for (const link of Array.from(doc.querySelectorAll("link[rel][href][type]"))) {
    const rel = (link.getAttribute("rel") ?? "").toLowerCase().split(/\s+/);
    if (!rel.includes("alternate") || !FEED_TYPES.has((link.getAttribute("type") ?? "").toLowerCase())) continue;
    const url = resolveURL(link.getAttribute("href"), baseURL);
    if (url && !found.includes(url)) found.push(url);
  }
  return found;
}

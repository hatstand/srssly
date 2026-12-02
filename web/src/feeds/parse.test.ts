import { describe, expect, it } from "vitest";
import { looksLikeHTML, parseFeed } from "./parse";
import { FeedError, itemDate } from "./types";

// Ported from FeedParserTests.swift so both parsers agree.
describe("parseFeed", () => {
  it("parses an RSS 2 comic with hover text in escaped HTML", () => {
    const feed = parseFeed(
      `<?xml version="1.0" encoding="utf-8"?>
      <rss version="2.0"><channel>
        <title>xkcd.com</title><link>https://xkcd.com/</link>
        <image><title>Image title</title><url>https://x/logo.png</url><link>https://x</link></image>
        <item>
          <title>Orbital Mechanics</title>
          <link>https://xkcd.com/3001/</link>
          <description>&lt;img src="https://imgs.xkcd.com/comics/orbital.png" title="Hover &amp;amp; text" alt="Orbital" /&gt;</description>
          <pubDate>Mon, 23 Nov 2026 05:00:00 -0000</pubDate>
          <guid>https://xkcd.com/3001/</guid>
        </item>
      </channel></rss>`,
      "https://xkcd.com/rss.xml",
    );
    expect(feed.format).toBe("rss2");
    expect(feed.title).toBe("xkcd.com");
    expect(feed.siteURL).toBe("https://xkcd.com/");
    const item = feed.items[0];
    expect(item?.title).toBe("Orbital Mechanics");
    expect(item?.link).toBe("https://xkcd.com/3001/");
    expect(item?.guid).toBe("https://xkcd.com/3001/");
    expect(item?.summaryHTML).toContain('title="Hover &amp; text"');
    expect(item?.published?.getTime()).toBe(1_795_410_000_000);
  });

  it("resolves relative links, and uses only permalink guids as links", () => {
    const feed = parseFeed(
      `<rss version="2.0"><channel><title>T</title>
      <item><title>A</title><guid isPermaLink="false">https://example.com/tag/123</guid></item>
      <item><title>B</title><guid>https://example.com/posts/b</guid></item>
      <item><title>C</title><link>/posts/c</link></item>
    </channel></rss>`,
      "https://example.com/feed/",
    );
    expect(feed.items.map((i) => i.link)).toEqual([
      undefined,
      "https://example.com/posts/b",
      "https://example.com/posts/c",
    ]);
  });

  it("parses Atom links, ids and dates", () => {
    const feed = parseFeed(
      `<feed xmlns="http://www.w3.org/2005/Atom">
        <title type="text">Project Zero</title>
        <link rel="self" href="https://googleprojectzero.blogspot.com/feeds/posts/default"/>
        <link rel="alternate" type="text/html" href="https://googleprojectzero.blogspot.com/"/>
        <entry>
          <id>tag:blogger.com,1999:blog-1.post-2</id>
          <published>2026-11-10T09:30:00.000-08:00</published>
          <updated>2026-11-11T10:00:00Z</updated>
          <title type="text">A bug</title>
          <link rel="replies" href="https://x/comments"/>
          <link rel="alternate" type="text/html" href="https://googleprojectzero.blogspot.com/2026/11/a-bug.html"/>
        </entry>
        <entry><id>urn:uuid:2</id><updated>2026-11-12T00:00:00Z</updated><link href="/2026/11/inline.html"/></entry>
      </feed>`,
      "https://googleprojectzero.blogspot.com/feeds/posts/default",
    );
    expect(feed.format).toBe("atom");
    expect(feed.title).toBe("Project Zero");
    expect(feed.siteURL).toBe("https://googleprojectzero.blogspot.com/");
    const [first, second] = feed.items;
    expect(first?.guid).toBe("tag:blogger.com,1999:blog-1.post-2");
    expect(first?.link).toBe("https://googleprojectzero.blogspot.com/2026/11/a-bug.html");
    expect(first?.published?.getTime()).toBe(1_794_331_800_000);
    expect(second?.link).toBe("https://googleprojectzero.blogspot.com/2026/11/inline.html");
    expect(second?.published).toBeUndefined();
    expect(second && itemDate(second)).toEqual(second?.updated);
  });

  it("parses RSS 1.0 with Dublin Core dates", () => {
    const feed = parseFeed(
      `<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
               xmlns="http://purl.org/rss/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/">
        <channel rdf:about="http://www.vgcats.com/"><title>VG Cats</title><link>http://www.vgcats.com/</link></channel>
        <item rdf:about="http://www.vgcats.com/comics/?strip_id=400">
          <title>Strip 400</title>
          <link>http://www.vgcats.com/comics/?strip_id=400</link>
          <dc:date>2026-10-01T12:00:00+00:00</dc:date>
        </item>
      </rdf:RDF>`,
      "http://www.vgcats.com/vgcats.rdf.xml",
    );
    expect(feed.format).toBe("rss1");
    expect(feed.title).toBe("VG Cats");
    expect(feed.items[0]?.link).toBe("http://www.vgcats.com/comics/?strip_id=400");
    expect(feed.items[0]?.published?.getTime()).toBe(1_790_856_000_000);
  });

  it("reads content:encoded, dc:creator and enclosures", () => {
    const feed = parseFeed(
      `<rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/"
           xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:media="http://search.yahoo.com/mrss/">
      <channel><title>The Old New Thing</title>
        <item>
          <title>Why is the sky blue?</title>
          <dc:creator><![CDATA[Raymond Chen]]></dc:creator>
          <description><![CDATA[<p>Short summary</p>]]></description>
          <content:encoded><![CDATA[<p>The whole <b>post</b>.</p>]]></content:encoded>
          <enclosure url="https://x/audio.mp3" length="1234" type="audio/mpeg"/>
          <media:group><media:content url="/strip.png"/><media:title>no</media:title></media:group>
        </item>
      </channel></rss>`,
      "https://x/feed/",
    );
    const item = feed.items[0];
    expect(item?.title).toBe("Why is the sky blue?");
    expect(item?.author).toBe("Raymond Chen");
    expect(item?.summaryHTML).toBe("<p>Short summary</p>");
    expect(item?.contentHTML).toBe("<p>The whole <b>post</b>.</p>");
    expect(item?.enclosures).toEqual([
      { url: "https://x/audio.mp3", mimeType: "audio/mpeg", length: 1234 },
      { url: "https://x/strip.png" },
    ]);
  });

  it("reads Atom HTML and XHTML content and authors", () => {
    const feed = parseFeed(`<feed xmlns="http://www.w3.org/2005/Atom">
      <entry>
        <content type="html">&lt;p&gt;Exploit &lt;i&gt;details&lt;/i&gt;&lt;/p&gt;</content>
        <author><name>Jann</name></author>
      </entry>
      <entry>
        <summary type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml"><p>Hello <a href="https://x">world</a> &amp; co</p></div></summary>
      </entry>
    </feed>`);
    const [first, second] = feed.items;
    expect(first?.contentHTML).toBe("<p>Exploit <i>details</i></p>");
    expect(first?.author).toBe("Jann");
    expect(second?.summaryHTML).toBe('<div><p>Hello <a href="https://x">world</a> &amp; co</p></div>');
  });

  it("recognises HTML pages and non-feed XML", () => {
    const kind = (text: string): string | undefined => {
      try {
        parseFeed(text);
      } catch (e) {
        return e instanceof FeedError ? e.detail.kind : "other";
      }
      return undefined;
    };
    expect(kind("<!DOCTYPE html><html><head></head><body></body></html>")).toBe("htmlPage");
    expect(kind(`<?xml version="1.0"?><urlset><url><loc>x</loc></url></urlset>`)).toBe("unrecognizedFormat");
    expect(kind("this is not xml at all")).toBe("malformed");
    expect(looksLikeHTML("\n  <!DOCTYPE html>\n<html>")).toBe(true);
    expect(looksLikeHTML(`<?xml version="1.0"?><rss>`)).toBe(false);
  });
});

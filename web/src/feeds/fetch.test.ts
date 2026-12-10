import { describe, expect, it } from "vitest";
import type { SignedHeaders } from "../keys";
import { RelayClient, type RelaySigner } from "../relay/client";
import { decode, fetchViaRelay, FetchError } from "./fetch";

// The client's own tests cover signing.
const signer: RelaySigner = {
  signRequest: () => ({ account: "a", time: "1", nonce: "n", signature: "s", free() {} }) as unknown as SignedHeaders,
};

function relayAnswering(response: () => Response) {
  const sent: Request[] = [];
  const transport: typeof fetch = async (input, init) => {
    sent.push(new Request(input, init));
    return response();
  };
  return { sent, relay: new RelayClient("https://relay.test", signer, transport) };
}

const upstream = (status: number, body: string | null, headers: Record<string, string> = {}) =>
  new Response(body, { status, headers: { "Srssly-Upstream-Status": String(status), ...headers } });

describe("fetchViaRelay", () => {
  it("asks the relay for the URL with the validators, and reads the result", async () => {
    const { sent, relay } = relayAnswering(() =>
      upstream(200, "<rss/>", {
        "Content-Type": "application/rss+xml",
        ETag: '"v2"',
        "Srssly-Final-Url": "https://example.com/feed.xml",
        "Srssly-Permanent-Url": "https://example.com/feed.xml",
      }),
    );
    const result = await fetchViaRelay(relay, "http://example.com/rss?a=1&b=2", { etag: '"v1"', lastModified: "Mon" });
    const request = sent[0]!;
    expect(new URL(request.url).pathname).toBe("/v1/fetch");
    expect(new URL(request.url).searchParams.get("url")).toBe("http://example.com/rss?a=1&b=2");
    expect(request.headers.get("If-None-Match")).toBe('"v1"');
    expect(request.headers.get("If-Modified-Since")).toBe("Mon");
    expect(result).toEqual({
      status: "ok",
      text: "<rss/>",
      contentType: "application/rss+xml",
      finalURL: "https://example.com/feed.xml",
      permanentURL: "https://example.com/feed.xml",
      validators: { etag: '"v2"' },
    });
  });

  it("keeps the old validators on 304", async () => {
    const { relay } = relayAnswering(() => upstream(304, null));
    expect(await fetchViaRelay(relay, "https://a.test/", { etag: "x" })).toEqual({
      status: "notModified",
      validators: { etag: "x" },
    });
  });

  it("tells the site's errors from the relay's", async () => {
    const site = relayAnswering(() => upstream(500, "<html>bonus</html>", { "Content-Type": "text/html" })).relay;
    await expect(fetchViaRelay(site, "https://a.test/")).rejects.toEqual(new FetchError(500, "<html>bonus</html>"));
    await expect(fetchViaRelay(site, "https://a.test/")).rejects.toMatchObject({ body: "<html>bonus</html>" });
    const own = relayAnswering(() => new Response('{"error":"upstream","message":"x"}', { status: 502 })).relay;
    await expect(fetchViaRelay(own, "https://a.test/")).rejects.toMatchObject({ name: "RelayError", code: "upstream" });
  });
});

describe("decode", () => {
  const latin1 = new Uint8Array([0x3c, 0x61, 0x3e, 0xe9]).buffer; // "<a>é" in ISO-8859-1
  it("uses the HTTP charset, then the XML prolog, then UTF-8", () => {
    expect(decode(latin1, "text/xml; charset=ISO-8859-1")).toBe("<a>é");
    const prolog = new Uint8Array([...new TextEncoder().encode('<?xml version="1.0" encoding="windows-1252"?>'), 0x80]);
    expect(decode(prolog.buffer, "text/xml")).toMatch(/€$/);
    expect(decode(new TextEncoder().encode("é").buffer, "text/xml; charset=bogus")).toBe("é");
  });
});

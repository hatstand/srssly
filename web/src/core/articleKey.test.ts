import { describe, expect, it } from "vitest";
import { articleKey } from "./articleKey";

// Cases from ArticleKeyTests.swift; the hex is SHA-256 of the identity, truncated to 16 bytes.
const sub = "6F1C2D3E-0000-4000-8000-000000000001";
const prefix = "6f1c2d3e-0000-4000-8000-000000000001:";

describe("articleKey", () => {
  it("uses the guid, scoped to the subscription", async () => {
    const a = await articleKey(sub, { guid: "https://xkcd.com/3000/" });
    expect(a).toBe(`${prefix}4c3d343156a0b4beb78e1a628fda44a6`);
    expect(await articleKey(sub, { guid: " https://xkcd.com/3000/\n", link: "ignored", title: "x", date: new Date() })).toBe(a);
    expect(await articleKey("00000000-0000-4000-8000-000000000002", { guid: "https://xkcd.com/3000/" })).not.toBe(a);
  });

  it("falls back to the link, then the title and date in whole seconds", async () => {
    expect(await articleKey(sub, { guid: "  ", link: "https://a/1" })).toBe(`${prefix}9467b6ae8857646d04b2ba1831c0d079`);
    const date = new Date(1_700_000_000_900);
    expect(await articleKey(sub, { title: "Hi", date })).toBe(`${prefix}0cf78089cbfb8e6e67e9be1b06217923`);
    expect(await articleKey(sub, {})).toBe(`${prefix}26cdccb151976a829fe1d91b377e5fb5`);
  });

  it("keeps a guid and a link with the same text apart", async () => {
    expect(await articleKey(sub, { guid: "x" })).not.toBe(await articleKey(sub, { link: "x" }));
  });
});

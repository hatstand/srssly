// Tests for the site scripts shared with iOS (sites/ at the top of the repo).
import { beforeAll, describe, expect, it } from "vitest";
import conformance from "../../../sites/conformance.json";
import type { Page, PageImage } from "../../../sites/types";

beforeAll(async () => {
  await import("../../../sites/sites.js");
});

/** A page that answers `images` from a table, as the apps' Rust-backed pages do. */
function fakePage(images: Record<string, PageImage[]>): Page & { asked: string[] } {
  const asked: string[] = [];
  return {
    url: "https://www.smbc-comics.com/comic/a",
    asked,
    images: async (selector) => {
      asked.push(selector);
      return images[selector] ?? [];
    },
  };
}

describe("site scripts", () => {
  it("speak the contract version the conformance cases are for", () => {
    expect(srsslySites.apiVersion).toBe(conformance.apiVersion);
  });

  it.each(conformance.siteFor)("find sites as the conformance cases say: %j", (c) => {
    const { articleHost, feedHost } = c as { articleHost?: string; feedHost?: string };
    expect(srsslySites.siteFor(articleHost, feedHost) ?? null).toEqual(c.expect);
  });

  it("read SMBC's comic and bonus panel off the page, hidden", async () => {
    const bonus = { url: "https://www.smbc-comics.com/comics/after.png" };
    const page = fakePage({ "#cc-comic, #aftercomic img": [bonus] });
    expect(await srsslySites.pageExtras("SMBC", page)).toEqual({ images: [bonus], hidden: true });
  });

  it("add nothing for sites without a page hook", async () => {
    const page = fakePage({});
    expect(await srsslySites.pageExtras("xkcd", page)).toEqual({ images: [], hidden: false });
    expect(await srsslySites.pageExtras("Unknown", page)).toEqual({ images: [], hidden: false });
    expect(page.asked).toEqual([]);
  });
});

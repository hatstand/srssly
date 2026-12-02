import { describe, expect, it } from "vitest";
import { hostOf, resolveURL } from "./url";

describe("resolveURL", () => {
  it("keeps absolute URLs as written", () => {
    // WHATWG URL would lowercase the host and add a slash, changing article keys.
    expect(resolveURL(" HTTPS://Example.com ", undefined)).toBe("HTTPS://Example.com");
  });

  it("resolves relative URLs against the feed", () => {
    expect(resolveURL("/a?b=1", "https://x.test/feed/")).toBe("https://x.test/a?b=1");
    expect(resolveURL("c", "https://x.test/feed/")).toBe("https://x.test/feed/c");
  });

  it("gives up on empty or unresolvable input", () => {
    expect(resolveURL("  ", "https://x.test/")).toBeUndefined();
    expect(resolveURL("/a", undefined)).toBeUndefined();
  });
});

describe("hostOf", () => {
  it("drops www. and case", () => {
    expect(hostOf("https://WWW.Example.com/x")).toBe("example.com");
    expect(hostOf("nope")).toBeUndefined();
  });
});

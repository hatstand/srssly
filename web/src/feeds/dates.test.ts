import { describe, expect, it } from "vitest";
import { parseFeedDate } from "./dates";

// The cases from FeedDatesTests.swift, so both parsers agree.
describe("parseFeedDate", () => {
  it.each([
    ["Mon, 23 Nov 2026 05:00:00 -0000", 1_795_410_000],
    ["Mon, 23 Nov 2026 05:00:00 GMT", 1_795_410_000],
    ["Mon, 23 Nov 2026 05:00:00 UT", 1_795_410_000],
    ["Mon, 23 Nov 2026 00:00:00 EST", 1_795_410_000],
    ["Mon, 23 Nov 2026 05:00 +0000", 1_795_410_000],
    ["23 Nov 2026 05:00:00 +0000", 1_795_410_000],
    ["2026-11-23T05:00:00Z", 1_795_410_000],
    ["2026-11-23T05:00:00.123Z", 1_795_410_000.123],
    ["2026-11-23T06:00:00+01:00", 1_795_410_000],
    ["2026-11-23T05:00:00", 1_795_410_000],
    ["  2026-11-23T05:00:00Z \n", 1_795_410_000],
  ])("parses %j", (raw, seconds) => {
    expect(parseFeedDate(raw)?.getTime()).toBeCloseTo(seconds * 1000, -1);
  });

  it("rejects nonsense", () => {
    expect(parseFeedDate("")).toBeUndefined();
    expect(parseFeedDate("yesterday")).toBeUndefined();
    expect(parseFeedDate("Mon, 23 Nov 2026 05:00:00 XYZ")).toBeUndefined();
  });
});

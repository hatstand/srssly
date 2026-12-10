import { describe, expect, it } from "vitest";
import { decodeRecord, encodeRecord, mergeRecord, recordName, type RecordContent } from "./record";

const subscription: RecordContent = {
  type: "subscription",
  id: "6ba7b810-9dad-51d1-80b4-00c04fd430c8",
  feedURL: "https://xkcd.com/atom.xml",
  title: "xkcd",
  folder: "Comics",
  sortKey: "n",
  cacheMode: "automatic",
  addedAtMs: 1_700_000_000_123,
  modifiedAtMs: 1_700_000_001_500,
};
const state: RecordContent = { type: "articleState", key: "6ba7b810-9dad-51d1-80b4-00c04fd430c8:abc", isRead: true, isStarred: false, modifiedAtMs: 5 };
const bytes = (s: string) => new TextEncoder().encode(s);

describe("record content", () => {
  it("round-trips, with sorted keys and unset fields left out", () => {
    expect(new TextDecoder().decode(encodeRecord(subscription))).toBe(
      '{"addedAtMs":1700000000123,"cacheMode":"automatic","feedURL":"https://xkcd.com/atom.xml","folder":"Comics",' +
        '"id":"6ba7b810-9dad-51d1-80b4-00c04fd430c8","modifiedAtMs":1700000001500,"sortKey":"n","title":"xkcd","type":"subscription"}',
    );
    expect(decodeRecord(encodeRecord(subscription))).toEqual(subscription);
    expect(decodeRecord(encodeRecord(state))).toEqual(state);
    expect(recordName(subscription)).toBe(subscription.id);
    expect(recordName(state)).toBe(state.key);
  });

  it("reads the iOS app's JSON, ignoring fields it doesn't know", () => {
    const ios = '{"type":"articleState","key":"k","isRead":true,"isStarred":true,"modifiedAtMs":9,"future":1}';
    expect(decodeRecord(bytes(ios))).toEqual({ type: "articleState", key: "k", isRead: true, isStarred: true, modifiedAtMs: 9 });
    const minimal = '{"type":"subscription","id":"ABC","feedURL":"https://a.test/","modifiedAtMs":1}';
    expect(decodeRecord(bytes(minimal))).toMatchObject({ id: "abc", title: "", sortKey: "n", cacheMode: "automatic", addedAtMs: 0 });
  });

  it("leaves newer types alone and refuses malformed records", () => {
    expect(decodeRecord(bytes('{"type":"folder","modifiedAtMs":1}'))).toBeUndefined();
    expect(() => decodeRecord(bytes('{"type":"subscription","modifiedAtMs":1}'))).toThrow();
    expect(() => decodeRecord(bytes('{"type":"articleState","key":"k"}'))).toThrow();
    expect(() => decodeRecord(bytes("[]"))).toThrow();
    expect(() => decodeRecord(new Uint8Array([0xff]))).toThrow();
  });
});

describe("mergeRecord", () => {
  const base = { ...subscription, modifiedAtMs: 1 };
  it("keeps each side's own changes", () => {
    const local = { ...base, title: "XKCD", modifiedAtMs: 10 };
    const remote = { ...base, folder: "Fun", modifiedAtMs: 5 };
    expect(mergeRecord(base, local, remote)).toEqual({ ...base, title: "XKCD", folder: "Fun", modifiedAtMs: 10 });
    const { folder: _, ...unfiled } = base;
    expect(mergeRecord(base, local, { ...unfiled, modifiedAtMs: 5 })).toEqual({ ...unfiled, title: "XKCD", modifiedAtMs: 10 });
  });

  it("gives a field both changed to the later edit, and a tie to the relay", () => {
    const local = { ...state, isRead: false, modifiedAtMs: 10 };
    expect(mergeRecord(state, local, { ...state, isRead: false, isStarred: true, modifiedAtMs: 20 })).toMatchObject({ isRead: false, isStarred: true });
    expect(mergeRecord(base, { ...base, title: "L", modifiedAtMs: 10 }, { ...base, title: "R", modifiedAtMs: 9 }).title).toBe("L");
    expect(mergeRecord(base, { ...base, title: "L", modifiedAtMs: 10 }, { ...base, title: "R", modifiedAtMs: 10 }).title).toBe("R");
  });

  it("takes the whole later record when there's no base", () => {
    const local = { ...base, title: "L", modifiedAtMs: 10 };
    expect(mergeRecord(undefined, local, { ...base, title: "R", modifiedAtMs: 10 })).toMatchObject({ title: "R", modifiedAtMs: 10 });
    expect(mergeRecord(undefined, local, { ...base, title: "R", modifiedAtMs: 3 })).toMatchObject({ title: "L", modifiedAtMs: 10 });
  });
});

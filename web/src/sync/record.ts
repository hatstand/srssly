import type { ArticleState, Subscription } from "../store/model";

/** The plaintext of one sync record (docs/sync-protocol.md, "Record content"). */
export type RecordContent =
  | ({ type: "subscription" } & Subscription)
  | ({ type: "articleState" } & ArticleState);

/** The name the record ID is derived from: a subscription's ID or an article state's key. */
export const recordName = (record: RecordContent): string => (record.type === "subscription" ? record.id : record.key);

/** JSON with sorted keys and unset optional fields left out. */
export function encodeRecord(record: RecordContent): Uint8Array<ArrayBuffer> {
  const entries = Object.entries(record).filter(([, value]) => value !== undefined);
  entries.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
  return new TextEncoder().encode(JSON.stringify(Object.fromEntries(entries)));
}

/** Decodes a record, ignoring unknown fields. Returns undefined for a type from a newer
 *  app, which is left alone; throws for a malformed record. */
export function decodeRecord(bytes: Uint8Array): RecordContent | undefined {
  const raw: unknown = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes));
  if (typeof raw !== "object" || raw === null) throw new Error("record is not an object");
  const r = raw as Record<string, unknown>;
  const str = (k: string) => (typeof r[k] === "string" ? (r[k] as string) : undefined);
  const num = (k: string) => (typeof r[k] === "number" && Number.isFinite(r[k]) ? (r[k] as number) : undefined);
  const modifiedAtMs = num("modifiedAtMs");
  if (modifiedAtMs === undefined) throw new Error("record has no modifiedAtMs");
  switch (r["type"]) {
    case "subscription": {
      const id = str("id")?.toLowerCase();
      const feedURL = str("feedURL");
      if (id === undefined || feedURL === undefined) throw new Error("subscription is missing id or feedURL");
      const siteURL = str("siteURL");
      const folder = str("folder");
      return {
        type: "subscription",
        id,
        feedURL,
        ...(siteURL !== undefined ? { siteURL } : {}),
        title: str("title") ?? "",
        ...(folder !== undefined ? { folder } : {}),
        sortKey: str("sortKey") ?? "n",
        cacheMode: str("cacheMode") ?? "automatic",
        addedAtMs: num("addedAtMs") ?? 0,
        modifiedAtMs,
      };
    }
    case "articleState": {
      const key = str("key");
      if (key === undefined) throw new Error("article state is missing its key");
      return { type: "articleState", key, isRead: r["isRead"] === true, isStarred: r["isStarred"] === true, modifiedAtMs };
    }
    default:
      return undefined;
  }
}

/** Merges the relay's copy into a local edit field by field against the copy both started
 *  from. Where both changed a field, the later modifiedAtMs wins and the relay wins a tie;
 *  with no base, the whole record goes the same way. */
export function mergeRecord<T extends RecordContent>(base: T | undefined, local: T, remote: T): T {
  const localWins = local.modifiedAtMs > remote.modifiedAtMs;
  const modifiedAtMs = Math.max(local.modifiedAtMs, remote.modifiedAtMs);
  if (base === undefined) return { ...(localWins ? local : remote), modifiedAtMs };
  const merged: Record<string, unknown> = {};
  const fields = new Set([...Object.keys(base), ...Object.keys(local), ...Object.keys(remote)]);
  for (const field of fields) {
    const [b, l, r] = [base, local, remote].map((x) => (x as unknown as Record<string, unknown>)[field]);
    const value = l === b ? r : r === b || l === r ? l : localWins ? l : r;
    if (value !== undefined) merged[field] = value;
  }
  return { ...(merged as T), modifiedAtMs };
}

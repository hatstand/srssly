import type { RecordKeys } from "../keys";
import { toBase64Url } from "../relay/base64";
import type { RelayClient } from "../relay/client";
import type { DB } from "../store/db";

/** Unsubscribes here, with its articles, and from the next sync on every device. Its
 *  article states stay, as on iOS. */
export async function removeSubscription(db: DB, id: string): Promise<void> {
  const tx = db.transaction(["subscriptions", "articles", "fetchState", "meta"], "readwrite");
  await tx.objectStore("subscriptions").delete(id);
  await tx.objectStore("fetchState").delete(id);
  const articles = tx.objectStore("articles");
  for (const key of await articles.index("bySubscription").getAllKeys(id)) await articles.delete(key);
  const meta = (await tx.objectStore("meta").get("sync")) ?? { setAside: [] };
  meta.deletions = [...new Set([...(meta.deletions ?? []), id])];
  await tx.objectStore("meta").put(meta, "sync");
  await tx.done;
}

/** Writes a tombstone for each deletion, at the version last seen. One that another
 *  device changed since is deleted anyway, at the version the relay reports. */
export async function pushDeletions(db: DB, relay: RelayClient, keys: RecordKeys): Promise<void> {
  const expected = new Map<string, number>();
  for (let round = 0; round < 3; round++) {
    const names = ((await db.get("meta", "sync"))?.deletions ?? []).slice(0, 200);
    if (names.length === 0) return;
    const byId = new Map(names.map((name) => [toBase64Url(keys.recordId(name)), name]));
    const writes = await Promise.all(
      [...byId].map(async ([id, name]) => ({
        id,
        expected_version: expected.get(name) ?? (await db.get("relay", name))?.version ?? 0,
        body: "",
      })),
    );
    const response = await relay.send("/v1/records", { method: "POST", body: new TextEncoder().encode(JSON.stringify({ writes })) });
    const { results } = (await response.json()) as { results: { id: string; status: string; version: number; body?: string }[] };
    const done = new Set<string>();
    for (const result of results) {
      const name = byId.get(result.id);
      if (name === undefined) continue;
      if (result.status === "ok" || result.body === "") done.add(name);
      else expected.set(name, result.version);
    }
    const tx = db.transaction(["meta", "relay"], "readwrite");
    const meta = (await tx.objectStore("meta").get("sync")) ?? { setAside: [] };
    meta.deletions = (meta.deletions ?? []).filter((name) => !done.has(name));
    await tx.objectStore("meta").put(meta, "sync");
    for (const name of done) await tx.objectStore("relay").delete(name);
    await tx.done;
  }
}

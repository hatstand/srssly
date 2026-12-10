import type { RecordKeys, Session } from "../keys";
import { fromBase64Url, toBase64Url } from "../relay/base64";
import type { RelayClient } from "../relay/client";
import type { DB } from "../store/db";
import { applyRemote, fields } from "./apply";
import { pushDeletions } from "./delete";
import { decodeRecord, encodeRecord, recordName, type RecordContent } from "./record";

const MAX_WRITES = 200;

type WriteResult =
  | { id: string; status: "ok"; version: number }
  | { id: string; status: "conflict"; version: number; body: string };

/** Local records the relay hasn't seen as they are now, with the version last seen. */
async function dirty(db: DB): Promise<{ content: RecordContent; version: number }[]> {
  const tx = db.transaction(["subscriptions", "states", "relay"]);
  const [subs, states, entries] = await Promise.all([
    tx.objectStore("subscriptions").getAll(),
    tx.objectStore("states").getAll(),
    tx.objectStore("relay").getAll(),
  ]);
  const seen = new Map(entries.map((entry) => [entry.name, entry]));
  const all: RecordContent[] = [
    ...subs.map((sub) => ({ type: "subscription" as const, ...sub })),
    ...states.map((state) => ({ type: "articleState" as const, ...state })),
  ];
  return all.flatMap((content) => {
    const entry = seen.get(recordName(content));
    return entry && fields(entry.base) === fields(content) ? [] : [{ content, version: entry?.version ?? 0 }];
  });
}

/** Sends local edits, 200 at a time. A write that conflicts with another device's is
 *  merged with it and sent again on the next round; a delete from elsewhere wins. */
export async function push(db: DB, relay: RelayClient, session: Session): Promise<void> {
  const keyring = (await db.get("meta", "sync"))?.keyring;
  if (keyring === undefined) return; // Nothing can be sealed before the first pull.
  const keys = session.openRecordKeys(fromBase64Url(keyring));
  try {
    await pushDeletions(db, relay, keys);
    for (let round = 0; round < 3; round++) {
      const pending = await dirty(db);
      if (pending.length === 0) return;
      for (let start = 0; start < pending.length; start += MAX_WRITES) {
        await send(db, relay, keys, pending.slice(start, start + MAX_WRITES));
      }
    }
  } finally {
    keys.free();
  }
}

async function send(db: DB, relay: RelayClient, keys: RecordKeys, batch: { content: RecordContent; version: number }[]) {
  const sent = new Map<string, RecordContent>();
  const writes = batch.map(({ content, version }) => {
    const sealed = keys.seal(recordName(content), encodeRecord(content));
    const id = toBase64Url(sealed.id);
    const body = toBase64Url(sealed.body);
    sealed.free();
    sent.set(id, content);
    return { id, expected_version: version, body };
  });
  const response = await relay.send("/v1/records", {
    method: "POST",
    body: new TextEncoder().encode(JSON.stringify({ writes })),
  });
  const { results } = (await response.json()) as { results: WriteResult[] };
  for (const result of results) {
    const content = sent.get(result.id);
    if (content === undefined) continue;
    const name = recordName(content);
    if (result.status === "ok") {
      await db.put("relay", { name, id: result.id, version: result.version, base: content });
    } else if (result.body === "") {
      const tx = db.transaction(["subscriptions", "states", "relay"], "readwrite");
      await tx.objectStore(content.type === "subscription" ? "subscriptions" : "states").delete(name);
      await tx.objectStore("relay").delete(name);
      await tx.done;
    } else {
      const decoded = decodeRecord(keys.open(fromBase64Url(result.id), fromBase64Url(result.body)));
      if (decoded !== undefined) await applyRemote(db, { id: result.id, version: result.version, content: decoded });
    }
  }
}

import type { DB, RemoteRecord } from "../store/db";
import { encodeRecord, mergeRecord, recordName, type RecordContent } from "./record";

type Tx = ReturnType<typeof transaction>;
const transaction = (db: DB) => db.transaction(["subscriptions", "states", "relay"], "readwrite");

/** The content without modifiedAtMs, which merges move on their own. */
const fields = (record: RecordContent): string => new TextDecoder().decode(encodeRecord({ ...record, modifiedAtMs: 0 }));

/** The local copy of a record, as record content. */
async function local(tx: Tx, record: RecordContent): Promise<RecordContent | undefined> {
  if (record.type === "subscription") {
    const sub = await tx.objectStore("subscriptions").get(record.id);
    return sub && { type: "subscription", ...sub };
  }
  const state = await tx.objectStore("states").get(record.key);
  return state && { type: "articleState", ...state };
}

async function put(tx: Tx, record: RecordContent): Promise<void> {
  if (record.type === "subscription") {
    const { type: _, ...sub } = record;
    await tx.objectStore("subscriptions").put(sub);
  } else {
    const { type: _, ...state } = record;
    await tx.objectStore("states").put(state);
  }
}

/** Applies one record from the relay in one transaction: a tombstone deletes the local
 *  copy; otherwise local edits the relay hasn't seen are merged with it, else the relay's
 *  copy replaces ours. Older versions than one already seen are ignored. */
export async function applyRemote(db: DB, remote: RemoteRecord): Promise<void> {
  const tx = transaction(db);
  const relay = tx.objectStore("relay");
  if (remote.content === undefined) {
    const entry = await relay.index("byId").get(remote.id);
    if (entry !== undefined && remote.version > entry.version) {
      await tx.objectStore(entry.base.type === "subscription" ? "subscriptions" : "states").delete(entry.name);
      await relay.delete(entry.name);
    }
    return tx.done;
  }
  const name = recordName(remote.content);
  const entry = await relay.get(name);
  if (entry === undefined || remote.version > entry.version) {
    const ours = await local(tx, remote.content);
    const edited = ours !== undefined && (entry === undefined || fields(ours) !== fields(entry.base));
    await put(tx, edited ? mergeRecord(entry?.base, ours, remote.content) : remote.content);
    await relay.put({ name, id: remote.id, version: remote.version, base: remote.content });
  }
  return tx.done;
}

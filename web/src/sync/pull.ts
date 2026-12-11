import type { RecordKeys, Session } from "../keys";
import { fromBase64Url } from "../relay/base64";
import { RelayError, type RelayClient } from "../relay/client";
import type { DB, SyncMeta } from "../store/db";
import { applyRemote } from "./apply";
import { decodeRecord, recordName } from "./record";

/** One record as /v1/changes serves it; an empty body is a tombstone. */
export interface Change {
  id: string;
  version: number;
  body: string;
}

interface ChangesPage {
  changes: Change[];
  cursor: string;
  more: boolean;
}

/** The keyring record's ID: 32 zero bytes. */
export const KEYRING_ID = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

async function changes(relay: RelayClient, cursor: string | undefined): Promise<ChangesPage> {
  const query = new URLSearchParams(cursor === undefined ? { limit: "500" } : { cursor, limit: "500" });
  return (await (await relay.send(`/v1/changes?${query}`)).json()) as ChangesPage;
}

/** Fetches what other devices wrote since the cursor and merges it in. When the relay
 *  can't use the cursor, fetches everything again: merging against each record's base
 *  keeps local edits. */
export async function pull(db: DB, relay: RelayClient, session: Session): Promise<void> {
  const meta: SyncMeta = (await db.get("meta", "sync")) ?? { setAside: [] };
  for (;;) {
    let page: ChangesPage;
    try {
      page = await changes(relay, meta.cursor);
    } catch (error) {
      if (!(error instanceof RelayError && error.code === "reset_required" && meta.cursor !== undefined)) throw error;
      delete meta.cursor;
      continue;
    }
    await apply(db, session, meta, page.changes, meta.cursor === undefined);
    meta.cursor = page.cursor;
    // Unsubscribing can add deletions while this runs: keep them.
    const tx = db.transaction("meta", "readwrite");
    const deletions = (await tx.store.get("sync"))?.deletions;
    if (deletions) meta.deletions = deletions;
    await tx.store.put(meta, "sync");
    await tx.done;
    if (!page.more) return;
  }
}

async function apply(db: DB, session: Session, meta: SyncMeta, page: Change[], restarted: boolean): Promise<void> {
  let list = page;
  // Records in the page may need a new keyring, and ones set aside earlier may open with it.
  const keyring = page.findLast((change) => change.id === KEYRING_ID);
  if (keyring !== undefined) {
    try {
      session.openRecordKeys(fromBase64Url(keyring.body)).free();
      meta.keyring = keyring.body;
      list = [...meta.setAside, ...page];
      meta.setAside = [];
    } catch (error) {
      console.error("Opening the keyring failed", error);
    }
  }
  let keys: RecordKeys | undefined;
  try {
    keys = meta.keyring === undefined ? undefined : session.openRecordKeys(fromBase64Url(meta.keyring));
    for (const change of list) {
      if (change.id === KEYRING_ID) continue;
      if (change.body === "") {
        await applyRemote(db, { id: change.id, version: change.version, content: undefined }, restarted);
        continue;
      }
      let plaintext: Uint8Array;
      try {
        if (keys === undefined) throw new Error("no keyring yet");
        plaintext = keys.open(fromBase64Url(change.id), fromBase64Url(change.body));
      } catch {
        meta.setAside = [...meta.setAside.filter((c) => c.id !== change.id), change];
        continue;
      }
      let content;
      try {
        content = decodeRecord(plaintext);
      } catch (error) {
        console.error("Skipping a record this app can't read", error);
        continue;
      }
      // Deleted here; the tombstone is on its way.
      if (content === undefined || meta.deletions?.includes(recordName(content))) continue;
      await applyRemote(db, { id: change.id, version: change.version, content }, restarted);
    }
  } finally {
    keys?.free();
  }
}

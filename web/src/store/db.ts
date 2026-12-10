import { type DBSchema, type IDBPDatabase, openDB } from "idb";
import type { RecordContent } from "../sync/record";
import type { ArticleState, Subscription } from "./model";

/** What this browser knows of one record on the relay. */
export interface RelayEntry {
  /** The record name (subscription ID or article state key). */
  name: string;
  /** The record ID, base64url. */
  id: string;
  /** The version last seen on the relay. */
  version: number;
  /** The content last seen on the relay: the base for merging local edits. */
  base: RecordContent;
}

/** Sync bookkeeping kept between visits. */
export interface SyncMeta {
  /** Where the next /changes fetch starts; undefined fetches everything. */
  cursor?: string;
  /** The keyring record's sealed body, base64url. */
  keyring?: string;
  /** Changes that couldn't be opened yet, retried when the keyring changes. */
  setAside: { id: string; version: number; body: string }[];
}

export interface SrsslyDB extends DBSchema {
  subscriptions: { key: string; value: Subscription };
  states: { key: string; value: ArticleState };
  relay: { key: string; value: RelayEntry; indexes: { byId: string } };
  meta: { key: "sync"; value: SyncMeta };
}

export type DB = IDBPDatabase<SrsslyDB>;

/** The account's library in this browser. One database per account, so signing in to
 *  another account never mixes the two. */
export function openLibraryDB(accountId: string): Promise<DB> {
  return openDB<SrsslyDB>(`srssly-${accountId}`, 1, {
    upgrade(db) {
      db.createObjectStore("subscriptions", { keyPath: "id" });
      db.createObjectStore("states", { keyPath: "key" });
      db.createObjectStore("relay", { keyPath: "name" }).createIndex("byId", "id", { unique: true });
      db.createObjectStore("meta");
    },
  });
}

/** A record as the relay serves it, opened: undefined content is a tombstone. */
export interface RemoteRecord {
  id: string;
  version: number;
  content: RecordContent | undefined;
}

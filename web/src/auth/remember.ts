import { openDB, type IDBPDatabase } from "idb";
import type { Keys, Session } from "../keys";

/** A signed-in account kept in this browser: the root sealed to a key that can't leave it.
 *  Mirrors the iOS app sealing to the Secure Enclave. */
interface Remembered {
  accountId: string;
  /** The account's key record (AccountKeys JSON) the session was checked against. */
  keysJson: string;
  sealedRoot: Uint8Array<ArrayBuffer>;
  /** The ephemeral ECDH public key the seal was made with (raw P-256 point). */
  context: Uint8Array<ArrayBuffer>;
  /** Non-extractable ECDH private key: scripts can use it here but never read it out. */
  deviceKey: CryptoKey;
}

const ECDH = { name: "ECDH", namedCurve: "P-256" } as const;
const STORE = "account";
const KEY = "current";

function open(name: string): Promise<IDBPDatabase> {
  return openDB(name, 1, { upgrade: (db) => void db.createObjectStore(STORE) });
}

async function deviceSecret(deviceKey: CryptoKey, ephemeral: CryptoKey): Promise<Uint8Array> {
  return new Uint8Array(await crypto.subtle.deriveBits({ name: "ECDH", public: ephemeral }, deviceKey, 256));
}

/** Seals the session's root to a new non-extractable key and keeps it, replacing any
 *  account remembered before. */
export async function remember(session: Session, keysJson: string, database = "srssly-device"): Promise<void> {
  const device = await crypto.subtle.generateKey(ECDH, false, ["deriveBits"]);
  const ephemeral = await crypto.subtle.generateKey(ECDH, false, ["deriveBits"]);
  const context = new Uint8Array(await crypto.subtle.exportKey("raw", ephemeral.publicKey));
  const sealedRoot = new Uint8Array(session.sealForDevice(await deviceSecret(device.privateKey, ephemeral.publicKey), context));
  const record: Remembered = { accountId: session.accountId, keysJson, sealedRoot, context, deviceKey: device.privateKey };
  const db = await open(database);
  try {
    await db.put(STORE, record, KEY);
  } finally {
    db.close();
  }
}

/** The remembered account's session, or undefined when none is kept. Throws the key
 *  core's error if the seal no longer opens (e.g. `decryption_failed`). */
export async function restore(keys: Keys, database = "srssly-device"): Promise<{ session: Session; keysJson: string } | undefined> {
  const db = await open(database);
  let record: Remembered | undefined;
  try {
    record = (await db.get(STORE, KEY)) as Remembered | undefined;
  } finally {
    db.close();
  }
  if (record === undefined) return undefined;
  const ephemeral = await crypto.subtle.importKey("raw", record.context, ECDH, false, []);
  const secret = await deviceSecret(record.deviceKey, ephemeral);
  const session = keys.sessionFromDeviceSeal(record.keysJson, record.sealedRoot, secret, record.context);
  return { session, keysJson: record.keysJson };
}

/** Signs this browser out: drops the sealed root and the key that opens it. */
export async function forget(database = "srssly-device"): Promise<void> {
  const db = await open(database);
  try {
    await db.delete(STORE, KEY);
  } finally {
    db.close();
  }
}

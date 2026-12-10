import type { DB } from "./db";
import type { ArticleState, Subscription } from "./model";

export type SyncStatus = { state: "idle" } | { state: "syncing" } | { state: "failed"; message: string };

/** What the UI shows, held in memory and read from IndexedDB, so the app renders from what
 *  it already has and never waits on the network. Subscribe with useSyncExternalStore on
 *  `version`. */
export class Library {
  subscriptions: Subscription[] = [];
  states = new Map<string, ArticleState>();
  sync: SyncStatus = { state: "idle" };
  loaded = false;

  readonly db: DB;
  private version = 0;
  private readonly listeners = new Set<() => void>();

  constructor(db: DB) {
    this.db = db;
  }

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  readonly snapshot = (): number => this.version;

  /** Reads everything again, after a load or a sync. */
  async reload(): Promise<void> {
    const tx = this.db.transaction(["subscriptions", "states"]);
    const [subscriptions, states] = await Promise.all([tx.objectStore("subscriptions").getAll(), tx.objectStore("states").getAll()]);
    this.subscriptions = subscriptions.sort((a, b) => compare(a.sortKey, b.sortKey) || compare(a.id, b.id));
    this.states = new Map(states.map((state) => [state.key, state]));
    this.loaded = true;
    this.changed();
  }

  setSync(status: SyncStatus): void {
    this.sync = status;
    this.changed();
  }

  private changed(): void {
    this.version++;
    for (const listener of this.listeners) listener();
  }
}

const compare = (a: string, b: string): number => (a < b ? -1 : a > b ? 1 : 0);

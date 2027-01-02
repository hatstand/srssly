import { useEffect, useState, useSyncExternalStore } from "react";
import type { Session } from "../keys";
import type { RelayClient } from "../relay/client";
import { openLibraryDB } from "../store/db";
import { Library } from "../store/library";
import { SyncLoop } from "../sync/loop";
import { pull } from "../sync/pull";
import { push } from "../sync/push";
import { refreshDue } from "../feeds/refresh";

/** The signed-in account's library, loaded from this browser first and then kept in sync.
 *  Undefined until IndexedDB opens. */
export function useLibrary(session: Session, relay: RelayClient): { library: Library | undefined; sync: SyncLoop | undefined } {
  const [opened, setOpened] = useState<{ library: Library; sync: SyncLoop }>();
  useEffect(() => {
    let stop: (() => void) | undefined;
    let close: (() => void) | undefined;
    let cancelled = false;
    void openLibraryDB(session.accountId).then(async (db) => {
      close = () => db.close();
      if (cancelled) return close();
      const library = new Library(db);
      await library.reload();
      // Sync first, so feeds added on another device are fetched in the same run.
      const sync = new SyncLoop(library, async () => {
        await pull(db, relay, session);
        await push(db, relay, session);
        await refreshDue(db, relay, Date.now(), library.refresh.set);
      });
      // Send edits soon, gathering a burst of them into one run.
      let pending: ReturnType<typeof setTimeout> | undefined;
      library.onEdit = () => {
        clearTimeout(pending);
        pending = setTimeout(() => void sync.syncNow(), 1000);
      };
      if (cancelled) return close();
      stop = sync.start();
      setOpened({ library, sync });
    });
    return () => {
      cancelled = true;
      stop?.();
      close?.();
      setOpened(undefined);
    };
  }, [session, relay]);
  useSyncExternalStore(opened?.library.subscribe ?? noSubscribe, opened?.library.snapshot ?? zero, opened?.library.snapshot ?? zero);
  return { library: opened?.library, sync: opened?.sync };
}

const noSubscribe = () => () => {};
const zero = () => 0;

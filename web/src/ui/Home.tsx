import type { Library } from "../store/library";
import type { Subscription } from "../store/model";

interface Props {
  library: Library | undefined;
  onSyncNow: () => void;
  onSignOut: () => void;
}

/** The signed-in app: subscriptions by folder, as the iOS app lists them. */
export function Home({ library, onSyncNow, onSignOut }: Props) {
  const folders = new Map<string, Subscription[]>();
  for (const sub of library?.subscriptions ?? []) folders.set(sub.folder ?? "", [...(folders.get(sub.folder ?? "") ?? []), sub]);
  const sync = library?.sync;
  return (
    <div className="app">
      <nav className="sidebar" aria-label="Subscriptions">
        <header className="pane-header">
          <h1>Srssly</h1>
          <button type="button" className="icon" title="Sync now" onClick={onSyncNow}>
            ↻
          </button>
        </header>
        {sync?.state === "failed" && <p className="error">Couldn't sync: {sync.message}</p>}
        {library?.loaded && library.subscriptions.length === 0 && (
          <p className="hint">{sync?.state === "syncing" ? "Syncing…" : "No subscriptions yet."}</p>
        )}
        {[...folders].map(([folder, subs]) => (
          <section key={folder} className="folder" aria-label={folder || "Subscriptions"}>
            {folder && <h2>{folder}</h2>}
            <ul>
              {subs.map((sub) => (
                <li key={sub.id} className="source" title={library?.fetchStates.get(sub.id)?.lastError}>
                  <span className="label">{sub.title || sub.feedURL}</span>
                  {library?.fetchStates.get(sub.id)?.lastError && <span className="failing">⚠</span>}
                  {library?.unreadCount(sub.id) ? <span className="count">{library.unreadCount(sub.id)}</span> : null}
                </li>
              ))}
            </ul>
          </section>
        ))}
        <button type="button" className="link" onClick={onSignOut}>
          Sign out
        </button>
      </nav>
    </div>
  );
}

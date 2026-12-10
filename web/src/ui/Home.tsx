import { useState } from "react";
import type { Library } from "../store/library";
import type { Subscription } from "../store/model";
import { ArticleList } from "./ArticleList";
import { Reader } from "./Reader";
import { articlesFor, sameSource, type Source, sourceTitle } from "./selection";

interface Props {
  library: Library | undefined;
  onSyncNow: () => void;
  onSignOut: () => void;
}

/** The signed-in app: subscriptions by folder, as the iOS app lists them, and the chosen
 *  source's articles. */
export function Home({ library, onSyncNow, onSignOut }: Props) {
  const [source, setSource] = useState<Source>({ kind: "unread" });
  const [selected, setSelected] = useState<string>();
  const [kept, setKept] = useState<ReadonlySet<string>>(new Set());
  const folders = new Map<string, Subscription[]>();
  for (const sub of library?.subscriptions ?? []) folders.set(sub.folder ?? "", [...(folders.get(sub.folder ?? "") ?? []), sub]);
  const sync = library?.sync;
  const choose = (next: Source) => {
    setSource(next);
    setSelected(undefined);
    setKept(new Set());
  };
  const open = (key: string) => {
    setSelected(key);
    setKept((keys) => new Set(keys).add(key));
    void library?.setState([key], { isRead: true });
  };
  const item = (target: Source, label: string, count?: number, error?: string) => (
    <li key={target.kind === "feed" ? target.id : target.kind}>
      <button
        type="button"
        className={`source${sameSource(target, source) ? " selected" : ""}`}
        title={error}
        onClick={() => choose(target)}
      >
        <span className="label">{label}</span>
        {error && <span className="failing">⚠</span>}
        {count ? <span className="count">{count}</span> : null}
      </button>
    </li>
  );
  const totalUnread = library?.articles.filter((a) => !library.isRead(a.key)).length;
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
        <ul>
          {item({ kind: "unread" }, "All unread", totalUnread)}
          {item({ kind: "starred" }, "Starred")}
        </ul>
        {library?.loaded && library.subscriptions.length === 0 && (
          <p className="hint">{sync?.state === "syncing" ? "Syncing…" : "No subscriptions yet."}</p>
        )}
        {[...folders].map(([folder, subs]) => (
          <section key={folder} className="folder" aria-label={folder || "Subscriptions"}>
            {folder && <h2>{folder}</h2>}
            <ul>
              {subs.map((sub) =>
                item({ kind: "feed", id: sub.id }, sub.title || sub.feedURL, library?.unreadCount(sub.id), library?.fetchStates.get(sub.id)?.lastError),
              )}
            </ul>
          </section>
        ))}
        <button type="button" className="link" onClick={onSignOut}>
          Sign out
        </button>
      </nav>
      {library && (
        <ArticleList
          library={library}
          title={sourceTitle(library, source)}
          articles={articlesFor(library, source, kept)}
          selected={selected}
          onSelect={open}
        />
      )}
      {library && <Reader library={library} articleKey={selected} />}
    </div>
  );
}

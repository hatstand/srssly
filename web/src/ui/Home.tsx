import { type FormEvent, useRef, useState } from "react";
import type { Library } from "../store/library";
import type { Subscription } from "../store/model";
import { ArticleList } from "./ArticleList";
import { EditFeed } from "./EditFeed";
import { Reader } from "./Reader";
import { RefreshStatus } from "./RefreshStatus";
import { RemoveFeed } from "./RemoveFeed";
import { articlesFor, sameSource, type Source, sourceTitle } from "./selection";
import { ShortcutHelp } from "./ShortcutHelp";
import { useShortcuts } from "./shortcuts";

interface Props {
  library: Library | undefined;
  /** Resolves when the sync and the feed refresh after it are over. */
  onSyncNow: () => Promise<void>;
  onSignOut: () => void;
  /** Subscribes to a feed or site URL; resolves to the subscription's ID. */
  onAdd: (url: string) => Promise<string>;
  onRemove: (id: string) => Promise<void>;
  /** Points a feed at another URL; rejects, saying why, if there's no usable feed there. */
  onChangeURL?: (id: string, url: string, signal: AbortSignal) => Promise<void>;
  /** Called when an article opens in the reader. */
  onOpenArticle?: (key: string) => void;
}

/** The signed-in app: subscriptions by folder, as the iOS app lists them, and the chosen
 *  source's articles. */
export function Home({ library, onSyncNow, onSignOut, onAdd, onRemove, onChangeURL, onOpenArticle }: Props) {
  const [url, setURL] = useState("");
  const [adding, setAdding] = useState(false);
  const [addError, setAddError] = useState<string>();
  const [source, setSource] = useState<Source>({ kind: "unread" });
  const [selected, setSelected] = useState<string>();
  const [kept, setKept] = useState<ReadonlySet<string>>(new Set());
  const addField = useRef<HTMLInputElement>(null);
  const [syncing, setSyncing] = useState(false);
  const [help, setHelp] = useState(false);
  const [editing, setEditing] = useState<string>();
  const [removing, setRemoving] = useState<string>();
  const folders = new Map<string, Subscription[]>();
  for (const sub of library?.subscriptions ?? []) folders.set(sub.folder ?? "", [...(folders.get(sub.folder ?? "") ?? []), sub]);
  const sync = library?.sync;
  // Only a sync asked for turns the button: the one every minute would be a distraction.
  const syncNow = () => {
    setSyncing(true);
    void onSyncNow().finally(() => setSyncing(false));
  };
  const choose = (next: Source) => {
    setSource(next);
    setSelected(undefined);
    setKept(new Set());
  };
  const open = (key: string) => {
    setSelected(key);
    setKept((keys) => new Set(keys).add(key));
    void library?.setState([key], { isRead: true });
    onOpenArticle?.(key);
  };
  const articles = library ? articlesFor(library, source, kept) : [];
  const sources: Source[] = [
    { kind: "unread" },
    { kind: "starred" },
    ...[...folders.values()].flat().map((sub): Source => ({ kind: "feed", id: sub.id })),
  ];
  // Google Reader's keys: j/k for the next and previous article, Shift for the next and
  // previous subscription, g then a letter to go to a list.
  const step = (delta: number) => {
    const index = articles.findIndex((a) => a.key === selected);
    const next = index === -1 ? (delta > 0 ? articles[0] : undefined) : articles[index + delta];
    if (next) open(next.key);
  };
  const stepSource = (delta: number) => {
    const next = sources[sources.findIndex((s) => sameSource(s, source)) + delta];
    if (next) choose(next);
  };
  const current = selected === undefined ? undefined : library?.articles.find((a) => a.key === selected);
  const edited = library?.subscriptions.find((s) => s.id === editing);
  const doomed = library?.subscriptions.find((s) => s.id === removing);
  // Dialogs are modal: keys behind them do nothing.
  useShortcuts(help || edited || doomed ? {} : {
    s: () => current && void library?.setState([current.key], { isStarred: !library.isStarred(current.key) }),
    m: () => current && void library?.setState([current.key], { isRead: !library.isRead(current.key) }),
    v: () => current?.link && void window.open(current.link, "_blank", "noopener,noreferrer"),
    A: () => library && void library.setState(articles.filter((a) => !library.isRead(a.key)).map((a) => a.key), { isRead: true }),
    r: syncNow,
    a: () => addField.current?.focus(),
    "?": () => setHelp(true),
    j: () => step(1),
    k: () => step(-1),
    J: () => stepSource(1),
    K: () => stepSource(-1),
    "g u": () => choose({ kind: "unread" }),
    "g s": () => choose({ kind: "starred" }),
  });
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
      {target.kind === "feed" && (
        <span className="feed-actions">
          <button type="button" title="Edit feed" aria-label={`Edit ${label}`} onClick={() => setEditing(target.id)}>
            ✎
          </button>
          <button type="button" title="Remove feed" aria-label={`Remove ${label}`} onClick={() => setRemoving(target.id)}>
            ✕
          </button>
        </span>
      )}
    </li>
  );
  const add = async (event: FormEvent) => {
    event.preventDefault();
    setAdding(true);
    setAddError(undefined);
    try {
      choose({ kind: "feed", id: await onAdd(url) });
      setURL("");
    } catch (error) {
      setAddError(error instanceof Error ? error.message : String(error));
    } finally {
      setAdding(false);
    }
  };
  const totalUnread = library?.articles.filter((a) => !library.isRead(a.key)).length;
  return (
    <div className="app">
      <nav className="sidebar" aria-label="Subscriptions">
        <header className="pane-header">
          <h1>Srssly</h1>
          <button type="button" className="icon" title="Sync now" aria-busy={syncing} onClick={syncNow}>
            <span className={syncing ? "spinning" : undefined}>↻</span>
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
        <form className="add-feed" onSubmit={(event) => void add(event)}>
          <input
            ref={addField}
            // Not type="url": that refuses "xkcd.com", which addSubscription takes.
            type="text"
            inputMode="url"
            autoCapitalize="off"
            autoCorrect="off"
            spellCheck={false}
            placeholder="Feed or site URL"
            aria-label="Feed or site URL"
            required
            value={url}
            onChange={(event) => setURL(event.target.value)}
          />
          <button type="submit" disabled={adding}>
            {adding ? "Adding…" : "Add"}
          </button>
        </form>
        {addError && <p className="error">{addError}</p>}
        <button type="button" className="link" onClick={() => setHelp(true)}>
          Keyboard shortcuts (?)
        </button>
        <button type="button" className="link" onClick={onSignOut}>
          Sign out
        </button>
      </nav>
      {library && edited && (
        <EditFeed
          subscription={edited}
          folders={[...folders.keys()].filter(Boolean).sort((a, b) => a.localeCompare(b))}
          onSave={async ({ url, ...edit }, signal) => {
            if (url !== undefined) await onChangeURL?.(edited.id, url, signal);
            await library.editSubscription(edited.id, edit);
          }}
          onClose={() => setEditing(undefined)}
        />
      )}
      {doomed && (
        <RemoveFeed
          name={doomed.title || doomed.feedURL}
          onRemove={() => {
            if (sameSource(source, { kind: "feed", id: doomed.id })) choose({ kind: "unread" });
            void onRemove(doomed.id);
          }}
          onClose={() => setRemoving(undefined)}
        />
      )}
      {help && <ShortcutHelp onClose={() => setHelp(false)} />}
      {library && (
        <ArticleList
          library={library}
          title={sourceTitle(library, source)}
          articles={articles}
          selected={selected}
          onSelect={open}
        />
      )}
      {library && <Reader library={library} articleKey={selected} />}
      {library && <RefreshStatus refresh={library.refresh} />}
    </div>
  );
}

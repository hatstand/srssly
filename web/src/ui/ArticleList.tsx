import { useEffect, useRef, useState } from "react";
import type { Library } from "../store/library";
import type { Article } from "../store/model";

interface Props {
  library: Library;
  title: string;
  articles: Article[];
  selected: string | undefined;
  onSelect: (key: string) => void;
  /** Set when the list is one feed's. */
  onUnsubscribe?: (() => void) | undefined;
}

const dateFormat = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });
const timeFormat = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });

export function formatDate(ms: number, now = new Date()): string {
  const date = new Date(ms);
  return date.toDateString() === now.toDateString() ? timeFormat.format(date) : dateFormat.format(date);
}

const snippets = new WeakMap<Article, string>();

/** A plain-text preview. DOMParser documents are inert: nothing in them loads or runs. */
export function snippet(article: Article): string {
  let text = snippets.get(article);
  if (text === undefined) {
    const html = article.summaryHTML ?? article.contentHTML ?? "";
    const body = new DOMParser().parseFromString(html, "text/html").body.textContent ?? "";
    text = body.replace(/\s+/g, " ").trim().slice(0, 160);
    snippets.set(article, text);
  }
  return text;
}

const PAGE = 300;

export function ArticleList({ library, title, articles, selected, onSelect, onUnsubscribe }: Props) {
  const [limit, setLimit] = useState(PAGE);
  const [confirming, setConfirming] = useState(false);
  const feeds = new Map(library.subscriptions.map((s) => [s.id, s.title || s.feedURL]));
  const pane = useRef<HTMLElement>(null);
  // Keep the selected row on screen as j and k move through the list.
  // A block body: newer browsers return a promise from scrollIntoView, and React would
  // call whatever an effect returns as its cleanup.
  useEffect(() => {
    pane.current?.querySelector(".row.selected")?.scrollIntoView?.({ block: "nearest" });
  }, [selected]);
  return (
    <section className="list" aria-label="Articles" ref={pane}>
      <header className="pane-header">
        <h2>{title}</h2>
        <button
          type="button"
          className="link"
          disabled={!articles.some((a) => !library.isRead(a.key))}
          onClick={() => void library.setState(articles.map((a) => a.key), { isRead: true })}
        >
          Mark all read
        </button>
        {onUnsubscribe && (
          <button type="button" className="link" onClick={() => (confirming ? onUnsubscribe() : setConfirming(true))} onBlur={() => setConfirming(false)}>
            {confirming ? "Really unsubscribe?" : "Unsubscribe"}
          </button>
        )}
      </header>
      {articles.length === 0 && <p className="hint">Nothing here.</p>}
      <ol>
        {articles.slice(0, limit).map((article) => (
          <li key={article.key}>
            <button
              type="button"
              className={`row${article.key === selected ? " selected" : ""}${library.isRead(article.key) ? " read" : ""}`}
              onClick={() => onSelect(article.key)}
            >
              <span className="meta">
                <span className="feed">{feeds.get(article.subscriptionID)}</span>
                {library.isStarred(article.key) && <span className="star">★</span>}
                <time dateTime={new Date(article.dateMs).toISOString()}>{formatDate(article.dateMs)}</time>
              </span>
              <span className="title">{article.title}</span>
              <span className="snippet">{snippet(article)}</span>
            </button>
          </li>
        ))}
      </ol>
      {articles.length > limit && (
        <button type="button" className="link more" onClick={() => setLimit((n) => n + PAGE)}>
          Show more
        </button>
      )}
    </section>
  );
}

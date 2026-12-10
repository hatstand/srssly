import { useMemo } from "react";
import { renderArticle } from "../reader/render";
import type { Library } from "../store/library";
import { formatDate } from "./ArticleList";

interface Props {
  library: Library;
  articleKey: string | undefined;
}

export function Reader({ library, articleKey }: Props) {
  const article = library.articles.find((a) => a.key === articleKey);
  const sub = library.subscriptions.find((s) => s.id === article?.subscriptionID);
  const html = useMemo(() => (article ? renderArticle(article, sub?.siteURL) : ""), [article, sub?.siteURL]);
  if (article === undefined) {
    return <section className="reader" aria-label="Article" />;
  }
  const starred = library.isStarred(article.key);
  const read = library.isRead(article.key);
  const byline = [sub?.title, article.author, formatDate(article.dateMs)].filter(Boolean).join(" · ");
  return (
    <section className="reader" aria-label="Article">
      <article>
        <h1>
          {article.link ? (
            <a href={article.link} target="_blank" rel="noopener noreferrer">
              {article.title}
            </a>
          ) : (
            article.title
          )}
        </h1>
        <p className="byline">{byline}</p>
        <p className="actions">
          <button type="button" className="link" onClick={() => void library.setState([article.key], { isStarred: !starred })}>
            {starred ? "★ Starred" : "☆ Star"}
          </button>
          <button type="button" className="link" onClick={() => void library.setState([article.key], { isRead: !read })}>
            {read ? "Mark unread" : "Mark read"}
          </button>
        </p>
        {/* Sanitised by renderArticle (DOMPurify). */}
        <div className="content" dangerouslySetInnerHTML={{ __html: html }} />
      </article>
    </section>
  );
}

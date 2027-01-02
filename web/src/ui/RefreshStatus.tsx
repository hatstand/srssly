import { useEffect, useSyncExternalStore } from "react";
import type { RefreshProgress } from "../feeds/refresh";
import type { Signal } from "../store/signal";

/** How long the outcome stays up. */
export const LINGER_MS = 4000;

/** As on iOS: feeds done out of total, what's being fetched, new articles and failures
 *  while feeds refresh, then the outcome, briefly. The sidebar marks which feeds failed. */
export function RefreshStatus({ refresh }: { refresh: Signal<RefreshProgress | undefined> }) {
  const progress = useSyncExternalStore(refresh.subscribe, refresh.get, refresh.get);
  useEffect(() => {
    if (!progress?.finished) return;
    const timer = setTimeout(() => refresh.set(undefined), LINGER_MS);
    return () => clearTimeout(timer);
  }, [progress, refresh]);
  const running = progress && !progress.finished;
  return (
    <div className={`refresh-status${progress ? " showing" : ""}`}>
      {/* Always here, as screen readers announce only changes to a region they know. They
          hear the outcome, not every feed. */}
      <p role="status">{progress?.finished && outcome(progress)}</p>
      {running && (
        <>
          <p>{[`Updating ${progress.done} of ${progress.total}`, ...counts(progress)].join(" · ")}</p>
          <progress aria-label="Updating feeds" value={progress.done} max={progress.total} />
          <p className="fetching">{fetching(progress.fetching)}</p>
        </>
      )}
    </div>
  );
}

function counts({ newArticles, failed }: RefreshProgress): string[] {
  return [...(newArticles ? [`${newArticles} new`] : []), ...(failed ? [`${failed} failed`] : [])];
}

function outcome({ newArticles, failed }: RefreshProgress): string {
  const articles = newArticles === 0 ? "No new articles" : newArticles === 1 ? "1 new article" : `${newArticles} new articles`;
  return failed ? `${articles} · ${failed} failed` : articles;
}

/** The oldest feed still going, since it's what the wait is on. */
function fetching([first, ...rest]: string[]): string {
  // A no-break space keeps the line's height.
  if (first === undefined) return "\u00a0";
  return rest.length ? `${first} and ${rest.length} more` : first;
}

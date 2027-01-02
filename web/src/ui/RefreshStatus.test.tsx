import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { RefreshProgress } from "../feeds/refresh";
import type { DB } from "../store/db";
import { Library } from "../store/library";
import { Home } from "./Home";
import { LINGER_MS } from "./RefreshStatus";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let container: HTMLDivElement;
beforeEach(() => void vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
  container.remove();
});

function mount(onSyncNow = async () => {}) {
  const library = Object.assign(new Library({} as DB), { loaded: true });
  container = document.body.appendChild(document.createElement("div"));
  act(() => createRoot(container).render(<Home library={library} onSyncNow={onSyncNow} onSignOut={() => {}} onAdd={async () => ""} onRemove={async () => {}} />));
  return (progress: Partial<RefreshProgress>) =>
    act(() => library.refresh.set({ total: 5, done: 0, failed: 0, newArticles: 0, fetching: [], finished: false, ...progress }));
}
const text = (selector = ".refresh-status") => container.querySelector(selector)?.textContent;

it("shows a refresh while it runs, then the outcome for a few seconds", () => {
  const report = mount();
  expect(text()).toBe("");
  report({ done: 2, newArticles: 3, failed: 1, fetching: ["xkcd", "SMBC", "jwz"] });
  expect(text()).toBe("Updating 2 of 5 · 3 new · 1 failedxkcd and 2 more");
  expect(container.querySelector("progress")?.value).toBe(2);
  // Not announced feed by feed.
  expect(text('[role="status"]')).toBe("");
  report({ done: 5, newArticles: 1, finished: true });
  expect(text('[role="status"]')).toBe("1 new article");
  expect(container.querySelector("progress")).toBeNull();
  act(() => void vi.advanceTimersByTime(LINGER_MS));
  expect(text()).toBe("");
});

it("keeps showing a refresh that starts while the last outcome is up", () => {
  const report = mount();
  report({ done: 5, finished: true });
  expect(text()).toBe("No new articles");
  report({ done: 1 });
  act(() => void vi.advanceTimersByTime(LINGER_MS));
  expect(text()).toContain("Updating 1 of 5");
});

it("turns the sync button until the sync asked for is over", async () => {
  let finish = () => {};
  mount(() => new Promise<void>((resolve) => (finish = resolve)));
  const button = container.querySelector<HTMLElement>('[title="Sync now"]');
  act(() => button?.click());
  expect(button?.ariaBusy ?? button?.getAttribute("aria-busy")).toBe("true");
  await act(async () => finish());
  expect(button?.getAttribute("aria-busy")).toBe("false");
});

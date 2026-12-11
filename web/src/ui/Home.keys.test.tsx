import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it } from "vitest";
import type { DB } from "../store/db";
import { Library } from "../store/library";
import type { Article, Subscription } from "../store/model";
import { Home } from "./Home";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const sub = (id: string): Subscription => ({ id, feedURL: `https://${id}.test/feed`, title: id, sortKey: id, cacheMode: "automatic", addedAtMs: 0, modifiedAtMs: 0 });
const article = (key: string, subscriptionID: string, dateMs: number): Article => ({ key, subscriptionID, title: key, dateMs, enclosures: [], firstSeenAtMs: 0 });

let container: HTMLDivElement;
afterEach(() => container.remove());

function mount() {
  const library = Object.assign(new Library({} as DB), {
    loaded: true,
    subscriptions: [sub("a"), sub("b")],
    articles: [article("a:1", "a", 3), article("a:2", "a", 2), article("b:1", "b", 1)],
    setState: async () => {},
  });
  container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  act(() => root.render(<Home library={library} onSyncNow={() => {}} onSignOut={() => {}} onAdd={async () => ""} onRemove={async () => {}} />));
}
const press = (key: string) => act(() => void window.dispatchEvent(new KeyboardEvent("keydown", { key })));
const selectedRow = () => container.querySelector(".row.selected .title")?.textContent;
const selectedSource = () => container.querySelector(".source.selected .label")?.textContent;

describe("Home shortcuts", () => {
  it("moves through articles with j and k", () => {
    mount();
    press("k");
    expect(selectedRow()).toBeUndefined();
    press("j");
    expect(selectedRow()).toBe("a:1");
    press("j");
    press("j");
    expect(selectedRow()).toBe("b:1");
    press("j");
    expect(selectedRow()).toBe("b:1");
    press("k");
    expect(selectedRow()).toBe("a:2");
  });

  it("moves through subscriptions with Shift+J and Shift+K, and goes to lists with g", () => {
    mount();
    expect(selectedSource()).toBe("All unread");
    press("J");
    expect(selectedSource()).toBe("Starred");
    press("J");
    expect(selectedSource()).toBe("a");
    press("K");
    expect(selectedSource()).toBe("Starred");
    press("g");
    press("u");
    expect(selectedSource()).toBe("All unread");
  });
});

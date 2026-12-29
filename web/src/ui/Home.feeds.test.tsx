import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it } from "vitest";
import type { DB } from "../store/db";
import { Library } from "../store/library";
import type { Subscription } from "../store/model";
import { Home } from "./Home";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const sub = (id: string, folder?: string): Subscription => ({
  id, feedURL: `https://${id}.test/feed`, title: id, sortKey: id, cacheMode: "automatic", addedAtMs: 0, modifiedAtMs: 0,
  ...(folder ? { folder } : {}),
});

let container: HTMLDivElement;
afterEach(() => container.remove());

function mount() {
  const removed: string[] = [];
  const library = Object.assign(new Library({} as DB), {
    loaded: true,
    subscriptions: [sub("a", "News"), sub("b", "Comics"), sub("c")],
  });
  container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  act(() => root.render(<Home library={library} onSyncNow={() => {}} onSignOut={() => {}} onAdd={async () => ""} onRemove={async (id) => void removed.push(id)} />));
  return { removed };
}
const find = <T extends Element>(selector: string) => {
  const element = container.querySelector<T>(selector);
  if (!element) throw new Error(`no ${selector}`);
  return element;
};
const click = (selector: string) => act(() => find<HTMLElement>(selector).click());
const selectedSource = () => find(".source.selected .label").textContent;
const press = (key: string) => act(() => void window.dispatchEvent(new KeyboardEvent("keydown", { key })));

describe("removing a feed", () => {
  it("asks first, then removes it and leaves its list", () => {
    const { removed } = mount();
    click('li:has([aria-label="Remove a"]) .source');
    expect(selectedSource()).toBe("a");
    click('[aria-label="Remove a"]');
    expect(find(".modal h1").textContent).toBe("Remove a?");
    expect(removed).toEqual([]);
    click(".modal .primary");
    expect(removed).toEqual(["a"]);
    expect(selectedSource()).toBe("All unread");
    expect(container.querySelector(".modal")).toBeNull();
  });

  it("stays on the list being read when another feed is removed", () => {
    const { removed } = mount();
    click('li:has([aria-label="Remove a"]) .source');
    click('[aria-label="Remove b"]');
    click(".modal .primary");
    expect(removed).toEqual(["b"]);
    expect(selectedSource()).toBe("a");
  });

  it("changes nothing on Cancel, and ignores shortcuts while open", () => {
    const { removed } = mount();
    click('[aria-label="Remove a"]');
    press("J");
    expect(selectedSource()).toBe("All unread");
    click(".modal button");
    expect(removed).toEqual([]);
    expect(container.querySelector(".modal")).toBeNull();
  });
});

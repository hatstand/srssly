import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it } from "vitest";
import type { DB } from "../store/db";
import { Library, type SubscriptionEdit } from "../store/library";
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
  const edits: [string, SubscriptionEdit][] = [];
  const library = Object.assign(new Library({} as DB), {
    loaded: true,
    subscriptions: [sub("a", "News"), sub("b", "Comics"), sub("c")],
    editSubscription: async (id: string, edit: SubscriptionEdit) => void edits.push([id, edit]),
  });
  container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  act(() => root.render(<Home library={library} onSyncNow={() => {}} onSignOut={() => {}} onAdd={async () => ""} onRemove={async (id) => void removed.push(id)} />));
  return { edits, removed };
}
const find = <T extends Element>(selector: string) => {
  const element = container.querySelector<T>(selector);
  if (!element) throw new Error(`no ${selector}`);
  return element;
};
const click = (selector: string) => act(() => find<HTMLElement>(selector).click());
/** Sets a field as typing or picking would, so React hears of it. */
const fill = (selector: string, value: string) =>
  act(() => {
    const field = find<HTMLInputElement | HTMLSelectElement>(selector);
    Object.getOwnPropertyDescriptor(Object.getPrototypeOf(field), "value")?.set?.call(field, value);
    field.dispatchEvent(new Event(field instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
  });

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

describe("editing a feed", () => {
  it("renames it and moves it to a folder already in use", () => {
    const { edits } = mount();
    click('[aria-label="Edit a"]');
    const folder = find<HTMLSelectElement>(".modal select");
    expect([...folder.options].map((o) => o.text)).toEqual(["None", "Comics", "News", "New folder…"]);
    expect(folder.selectedOptions[0]?.text).toBe("News");
    fill('.modal [name="title"]', "Renamed");
    fill(".modal select", "0");
    click('.modal [type="submit"]');
    expect(edits).toEqual([["a", { title: "Renamed", folder: "Comics" }]]);
    expect(container.querySelector(".modal")).toBeNull();
  });

  it("takes a feed out of its folder, or into a new one", () => {
    const { edits } = mount();
    click('[aria-label="Edit a"]');
    fill(".modal select", "none");
    click('.modal [type="submit"]');
    click('[aria-label="Edit c"]');
    expect(find<HTMLSelectElement>(".modal select").value).toBe("none");
    fill(".modal select", "new");
    fill('.modal [name="newFolder"]', "Tech");
    click('.modal [type="submit"]');
    expect(edits).toEqual([["a", { title: "a", folder: undefined }], ["c", { title: "c", folder: "Tech" }]]);
  });

  it("changes nothing on Cancel, and ignores shortcuts while open", () => {
    const { edits } = mount();
    click('[aria-label="Edit a"]');
    press("J");
    expect(selectedSource()).toBe("All unread");
    click('.modal [type="button"]');
    expect(edits).toEqual([]);
    expect(container.querySelector(".modal")).toBeNull();
  });
});

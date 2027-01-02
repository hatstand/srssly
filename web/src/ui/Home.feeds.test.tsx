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

function mount(onChangeURL: (id: string, url: string, signal: AbortSignal) => Promise<void> = async () => {}) {
  const removed: string[] = [];
  const edits: [string, SubscriptionEdit][] = [];
  const library = Object.assign(new Library({} as DB), {
    loaded: true,
    subscriptions: [sub("a", "News"), sub("b", "Comics"), sub("c")],
    editSubscription: async (id: string, edit: SubscriptionEdit) => void edits.push([id, edit]),
  });
  container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  act(() => root.render(<Home library={library} onSyncNow={async () => {}} onSignOut={() => {}} onAdd={async () => ""} onRemove={async (id) => void removed.push(id)} onChangeURL={onChangeURL} />));
  return { edits, removed };
}
const find = <T extends Element>(selector: string) => {
  const element = container.querySelector<T>(selector);
  if (!element) throw new Error(`no ${selector}`);
  return element;
};
const click = (selector: string) => act(() => find<HTMLElement>(selector).click());
/** Saves the edit dialog and lets what that started finish. */
const save = () => act(async () => find<HTMLElement>('.modal [type="submit"]').click());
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
  it("renames it and moves it to a folder already in use", async () => {
    const { edits } = mount();
    click('[aria-label="Edit a"]');
    const folder = find<HTMLSelectElement>(".modal select");
    expect([...folder.options].map((o) => o.text)).toEqual(["None", "Comics", "News", "New folder…"]);
    expect(folder.selectedOptions[0]?.text).toBe("News");
    fill('.modal [name="title"]', "Renamed");
    fill(".modal select", "0");
    await save();
    expect(edits).toEqual([["a", { title: "Renamed", folder: "Comics" }]]);
    expect(container.querySelector(".modal")).toBeNull();
  });

  it("takes a feed out of its folder, or into a new one", async () => {
    const { edits } = mount();
    click('[aria-label="Edit a"]');
    fill(".modal select", "none");
    await save();
    click('[aria-label="Edit c"]');
    expect(find<HTMLSelectElement>(".modal select").value).toBe("none");
    fill(".modal select", "new");
    fill('.modal [name="newFolder"]', "Tech");
    await save();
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

  it("changes the URL before the rest, and only when it was edited", async () => {
    const urls: string[][] = [];
    const { edits } = mount(async (id, url) => void urls.push([id, url]));
    click('[aria-label="Edit a"]');
    expect(find<HTMLInputElement>('.modal [name="url"]').value).toBe("https://a.test/feed");
    await save();
    expect(urls).toEqual([]);
    click('[aria-label="Edit a"]');
    fill('.modal [name="url"]', "new.test");
    await save();
    expect(urls).toEqual([["a", "new.test"]]);
    expect(edits).toHaveLength(2);
  });

  it("stays open with the reason when the URL is no good, saving nothing", async () => {
    const { edits } = mount(async () => Promise.reject(new Error("HTTP 404")));
    click('[aria-label="Edit a"]');
    fill('.modal [name="title"]', "Renamed");
    fill('.modal [name="url"]', "bad.test");
    await save();
    expect(find('.modal [role="alert"]').textContent).toBe("HTTP 404");
    expect(find<HTMLInputElement>('.modal [name="title"]').value).toBe("Renamed");
    expect(find<HTMLButtonElement>('.modal [type="submit"]').disabled).toBe(false);
    expect(edits).toEqual([]);
  });

  it("drops the change when cancelled while the URL is being checked", async () => {
    // As changeFeedURL does: finds the feed, then sees whether it's still wanted.
    let found = () => {};
    const { edits } = mount(async (_id, _url, signal) => {
      await new Promise<void>((resolve) => (found = resolve));
      signal.throwIfAborted();
    });
    click('[aria-label="Edit a"]');
    fill('.modal [name="url"]', "slow.test");
    await save();
    expect(find('.modal [type="submit"]').textContent).toBe("Saving…");
    click('.modal [type="button"]');
    click('[aria-label="Edit b"]');
    await act(async () => found());
    expect(edits).toEqual([]);
    // The dialog opened since is left alone.
    expect(find<HTMLInputElement>('.modal [name="title"]').value).toBe("b");
  });
});

import { describe, expect, it } from "vitest";
import { SEQUENCE_MS, Shortcuts } from "./shortcuts";

const noop = () => {};
const bindings = { j: noop, J: noop, "?": noop, "g u": noop, "g s": noop };

const key = (key: string, init: KeyboardEventInit = {}, target?: HTMLElement) => {
  const event = new KeyboardEvent("keydown", { key, ...init, bubbles: true });
  if (target) Object.defineProperty(event, "target", { value: target });
  return event;
};

describe("Shortcuts", () => {
  it("matches single keys, case and all", () => {
    const shortcuts = new Shortcuts();
    expect(shortcuts.match(key("j"), bindings)).toBe("j");
    expect(shortcuts.match(key("J", { shiftKey: true }), bindings)).toBe("J");
    expect(shortcuts.match(key("?", { shiftKey: true }), bindings)).toBe("?");
    expect(shortcuts.match(key("x"), bindings)).toBeUndefined();
  });

  it("leaves keys with Ctrl, Cmd or Alt to the browser", () => {
    const shortcuts = new Shortcuts();
    expect(shortcuts.match(key("j", { ctrlKey: true }), bindings)).toBeUndefined();
    expect(shortcuts.match(key("j", { metaKey: true }), bindings)).toBeUndefined();
    expect(shortcuts.match(key("j", { altKey: true }), bindings)).toBeUndefined();
  });

  it("never takes typing from a text field", () => {
    const shortcuts = new Shortcuts();
    expect(shortcuts.match(key("j", {}, document.createElement("input")), bindings)).toBeUndefined();
    expect(shortcuts.match(key("j", {}, document.createElement("textarea")), bindings)).toBeUndefined();
    expect(shortcuts.match(key("j", {}, document.createElement("button")), bindings)).toBe("j");
  });

  it("matches g sequences within the time limit", () => {
    let nowMs = 0;
    const shortcuts = new Shortcuts(() => nowMs);
    expect(shortcuts.match(key("g"), bindings)).toBeUndefined();
    expect(shortcuts.match(key("u"), bindings)).toBe("g u");
    shortcuts.match(key("g"), bindings);
    nowMs += SEQUENCE_MS + 1;
    expect(shortcuts.match(key("s"), bindings)).toBeUndefined();
    // A key that ends no sequence still works on its own.
    shortcuts.match(key("g"), bindings);
    expect(shortcuts.match(key("j"), bindings)).toBe("j");
  });
});

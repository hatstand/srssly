import { useEffect, useRef } from "react";

/** Keys as Gmail and Google Reader name them: "j", "J" (Shift+J), "?", "Enter", and
 *  two-key sequences such as "g u". */
export type Bindings = Readonly<Record<string, () => void>>;

/** How long the second key of a "g" sequence may take. */
export const SEQUENCE_MS = 1500;

/** True when the key belongs to whatever has focus: a text field, a select, or editable
 *  content. Shortcuts never take typing away. */
function typing(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
}

/** Matches keydown events against bindings. Separate from the hook so it can be tested
 *  without React. */
export class Shortcuts {
  private pending: { key: string; atMs: number } | undefined;
  private readonly now: () => number;

  constructor(now: () => number = Date.now) {
    this.now = now;
  }

  /** The binding the event triggers, if any. */
  match(event: KeyboardEvent, bindings: Bindings): string | undefined {
    if (event.ctrlKey || event.metaKey || event.altKey || event.isComposing || typing(event.target)) {
      this.pending = undefined;
      return undefined;
    }
    const key = event.key;
    const pending = this.pending;
    this.pending = undefined;
    if (pending && this.now() - pending.atMs <= SEQUENCE_MS) {
      const sequence = `${pending.key} ${key}`;
      if (sequence in bindings) return sequence;
    }
    if (Object.keys(bindings).some((name) => name.startsWith(`${key} `))) {
      this.pending = { key, atMs: this.now() };
      return undefined;
    }
    return key in bindings ? key : undefined;
  }
}

/** Calls the bound function for each shortcut pressed while the page has focus. */
export function useShortcuts(bindings: Bindings): void {
  // The latest bindings, without re-adding the listener every render.
  const current = useRef(bindings);
  current.current = bindings;
  useEffect(() => {
    const shortcuts = new Shortcuts();
    const onKeyDown = (event: KeyboardEvent) => {
      const name = shortcuts.match(event, current.current);
      if (name === undefined) return;
      event.preventDefault();
      current.current[name]?.();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);
}

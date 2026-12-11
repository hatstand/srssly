import { useEffect, useRef } from "react";

/** The shortcuts Home binds, in the order the help lists them. */
export const SHORTCUTS: readonly (readonly [keys: string, action: string])[] = [
  ["j / k", "Next / previous article"],
  ["Shift+J / Shift+K", "Next / previous subscription"],
  ["s", "Star or unstar"],
  ["m", "Mark read or unread"],
  ["v", "Open the original page"],
  ["Shift+A", "Mark all read"],
  ["g then u", "Go to All unread"],
  ["g then s", "Go to Starred"],
  ["r", "Sync now"],
  ["a", "Add a subscription"],
  ["?", "Show these shortcuts"],
];

/** A modal list of the shortcuts. Esc, the button or a click outside closes it. */
export function ShortcutHelp({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const element = dialog.current;
    // jsdom has no showModal.
    if (element && !element.open) element.showModal?.();
  }, []);
  return (
    <dialog
      ref={dialog}
      className="shortcut-help"
      aria-label="Keyboard shortcuts"
      onClose={onClose}
      onClick={(event) => event.target === dialog.current && onClose()}
    >
      <h2>Keyboard shortcuts</h2>
      <dl>
        {SHORTCUTS.map(([keys, action]) => (
          <div key={keys}>
            <dt>
              <kbd>{keys}</kbd>
            </dt>
            <dd>{action}</dd>
          </div>
        ))}
      </dl>
      <button type="button" onClick={onClose}>
        Close
      </button>
    </dialog>
  );
}

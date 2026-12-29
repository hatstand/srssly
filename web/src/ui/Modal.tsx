import { type ReactNode, useEffect, useRef } from "react";

interface Props {
  title: string;
  onClose: () => void;
  /** Gets `close`, which hands focus back to the button that opened the dialog. */
  children: (close: () => void) => ReactNode;
}

/** A titled modal dialog, open while it's mounted. Esc closes it; a click outside doesn't,
 *  so a stray one can't lose what was typed. */
export function Modal({ title, onClose, children }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const element = dialog.current;
    // jsdom has no showModal or close.
    if (element && !element.open) element.showModal?.();
  }, []);
  // Closing fires onClose. Unmounting an open dialog instead would drop the focus.
  const close = () => (dialog.current?.open ? dialog.current.close() : onClose());
  return (
    <dialog ref={dialog} className="modal" aria-labelledby="modal-title" onClose={onClose}>
      <h1 id="modal-title">{title}</h1>
      {children(close)}
    </dialog>
  );
}

import { type FormEvent, useEffect, useRef, useState } from "react";
import type { SubscriptionEdit } from "../store/library";
import type { Subscription } from "../store/model";
import { Modal } from "./Modal";

interface Props {
  subscription: Subscription;
  /** The folders in use. */
  folders: string[];
  /** `url` is set if it was changed. Rejects, saying why, if the feed can't be saved. */
  onSave: (edit: SubscriptionEdit & { url?: string }, signal: AbortSignal) => Promise<void>;
  onClose: () => void;
}

/** Edits a feed's name, URL and folder. As on iOS, the folder is picked from those
 *  in use, or a new one is named. */
export function EditFeed({ subscription, folders: current, onSave, onClose }: Props) {
  const [title, setTitle] = useState(subscription.title);
  // As they were on opening: a sync meanwhile mustn't move the choice to another folder.
  const [folders] = useState(current);
  // An index into `folders`, so a folder may have any name.
  const [choice, setChoice] = useState(String(subscription.folder ? folders.indexOf(subscription.folder) : "none"));
  const [newFolder, setNewFolder] = useState("");
  // As it was on opening: a sync meanwhile mustn't make an untouched URL look changed.
  const [oldURL] = useState(subscription.feedURL);
  const [url, setURL] = useState(oldURL);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string>();
  // Closing the dialog while a new URL is being checked cancels the change.
  const check = useRef<AbortController>(undefined);
  useEffect(() => () => check.current?.abort(), []);
  const save = async (event: FormEvent, close: () => void) => {
    event.preventDefault();
    const { signal } = (check.current = new AbortController());
    setSaving(true);
    setError(undefined);
    try {
      const folder = choice === "new" ? newFolder : folders[Number(choice)];
      await onSave({ title, folder, ...(url.trim() === oldURL ? {} : { url }) }, signal);
      if (!signal.aborted) close();
    } catch (error) {
      if (!signal.aborted) setError(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving(false);
    }
  };
  return (
    <Modal title="Edit feed" onClose={onClose}>
      {(close) => (
        <form onSubmit={(event) => void save(event, close)}>
          <label>
            Name
            <input type="text" name="title" autoFocus placeholder={subscription.feedURL} value={title} onChange={(event) => setTitle(event.target.value)} />
          </label>
          <label>
            Feed or site URL
            {/* Not type="url", as in the add form. */}
            <input type="text" inputMode="url" autoCapitalize="off" autoCorrect="off" spellCheck={false} name="url" required value={url} onChange={(event) => setURL(event.target.value)} />
          </label>
          <label>
            Folder
            <select name="folder" value={choice} onChange={(event) => setChoice(event.target.value)}>
              <option value="none">None</option>
              {folders.map((folder, index) => (
                <option key={folder} value={index}>
                  {folder}
                </option>
              ))}
              <option value="new">New folder…</option>
            </select>
          </label>
          {choice === "new" && (
            <label>
              New folder name
              <input type="text" name="newFolder" autoFocus required pattern=".*\S.*" value={newFolder} onChange={(event) => setNewFolder(event.target.value)} />
            </label>
          )}
          {error && (
            <p className="error" role="alert">
              {error}
            </p>
          )}
          <div className="buttons">
            <button type="button" onClick={close}>
              Cancel
            </button>
            <button type="submit" className="primary" disabled={saving}>
              {saving ? "Saving…" : "Save"}
            </button>
          </div>
        </form>
      )}
    </Modal>
  );
}

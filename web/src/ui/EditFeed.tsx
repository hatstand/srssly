import { type FormEvent, useState } from "react";
import type { SubscriptionEdit } from "../store/library";
import type { Subscription } from "../store/model";
import { Modal } from "./Modal";

interface Props {
  subscription: Subscription;
  /** The folders in use. */
  folders: string[];
  onSave: (edit: SubscriptionEdit) => void;
  onClose: () => void;
}

/** Renames a feed and moves it between folders. As on iOS, the folder is picked from those
 *  in use, or a new one is named. */
export function EditFeed({ subscription, folders: current, onSave, onClose }: Props) {
  const [title, setTitle] = useState(subscription.title);
  // As they were on opening: a sync meanwhile mustn't move the choice to another folder.
  const [folders] = useState(current);
  // An index into `folders`, so a folder may have any name.
  const [choice, setChoice] = useState(String(subscription.folder ? folders.indexOf(subscription.folder) : "none"));
  const [newFolder, setNewFolder] = useState("");
  const save = (event: FormEvent, close: () => void) => {
    event.preventDefault();
    onSave({ title, folder: choice === "new" ? newFolder : folders[Number(choice)] });
    close();
  };
  return (
    <Modal title="Edit feed" onClose={onClose}>
      {(close) => (
        <form onSubmit={(event) => save(event, close)}>
          <label>
            Name
            <input type="text" name="title" autoFocus placeholder={subscription.feedURL} value={title} onChange={(event) => setTitle(event.target.value)} />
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
          <p className="feed-url">{subscription.feedURL}</p>
          <div className="buttons">
            <button type="button" onClick={close}>
              Cancel
            </button>
            <button type="submit" className="primary">
              Save
            </button>
          </div>
        </form>
      )}
    </Modal>
  );
}

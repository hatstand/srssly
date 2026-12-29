import { Modal } from "./Modal";

/** Asks before unsubscribing, as it can't be undone and reaches every device. */
export function RemoveFeed({ name, onRemove, onClose }: { name: string; onRemove: () => void; onClose: () => void }) {
  return (
    <Modal title={`Remove ${name}?`} onClose={onClose}>
      {(close) => (
        <>
          <p>This unsubscribes you on all your devices.</p>
          <div className="buttons">
            <button type="button" autoFocus onClick={close}>
              Cancel
            </button>
            <button
              type="button"
              className="primary"
              onClick={() => {
                close();
                onRemove();
              }}
            >
              Remove
            </button>
          </div>
        </>
      )}
    </Modal>
  );
}

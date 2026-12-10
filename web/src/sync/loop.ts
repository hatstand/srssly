import type { Library } from "../store/library";

/** Runs sync on start, every minute while open, and whenever the page comes back into
 *  view (docs/sync-protocol.md: there is no push channel). One run at a time; a request
 *  during a run runs once more after it. */
export class SyncLoop {
  private running: Promise<void> | undefined;
  private again = false;
  private readonly library: Library;
  private readonly run: () => Promise<void>;

  constructor(library: Library, run: () => Promise<void>) {
    this.library = library;
    this.run = run;
  }

  start(intervalMs = 60_000, doc: Document = document): () => void {
    const onVisible = () => {
      if (doc.visibilityState === "visible") void this.syncNow();
    };
    const timer = setInterval(onVisible, intervalMs);
    doc.addEventListener("visibilitychange", onVisible);
    void this.syncNow();
    return () => {
      clearInterval(timer);
      doc.removeEventListener("visibilitychange", onVisible);
    };
  }

  syncNow(): Promise<void> {
    if (this.running) {
      this.again = true;
      return this.running;
    }
    this.running = this.loop().finally(() => (this.running = undefined));
    return this.running;
  }

  private async loop(): Promise<void> {
    do {
      this.again = false;
      this.library.setSync({ state: "syncing" });
      try {
        await this.run();
        this.library.setSync({ state: "idle" });
      } catch (error) {
        this.library.setSync({ state: "failed", message: error instanceof Error ? error.message : String(error) });
      }
      await this.library.reload();
    } while (this.again);
  }
}

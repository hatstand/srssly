import { loadKeys, type Keys, type Session } from "../keys";
import { RelayClient, RelayError } from "../relay/client";
import { getPasskey, PasskeyError, signInWithPasskey } from "./passkey";
import { forget, remember, restore } from "./remember";

export type AccountState =
  | { status: "loading" }
  | { status: "signedOut"; error?: string }
  | { status: "signingIn" }
  | { status: "signedIn"; session: Session; relay: RelayClient; keysJson: string };

export interface AccountDeps {
  origin: string;
  loadKeys: () => Promise<Keys>;
  getPasskey: typeof getPasskey;
  signInWithPasskey: typeof signInWithPasskey;
  remember: (session: Session, keysJson: string) => Promise<void>;
  restore: (keys: Keys) => Promise<{ session: Session; keysJson: string } | undefined>;
  forget: () => Promise<void>;
}

const defaults = (): AccountDeps => ({
  origin: location.origin,
  loadKeys,
  getPasskey: (keys) => getPasskey(keys),
  signInWithPasskey,
  remember: (session, keysJson) => remember(session, keysJson),
  restore: (keys) => restore(keys),
  forget: () => forget(),
});

/** Who is signed in to sync in this browser. Subscribe from React with useSyncExternalStore. */
export class Account {
  private state: AccountState = { status: "loading" };
  private readonly listeners = new Set<() => void>();
  private readonly deps: AccountDeps;

  constructor(deps: AccountDeps = defaults()) {
    this.deps = deps;
  }

  readonly snapshot = (): AccountState => this.state;

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  /** Picks up the account remembered from an earlier visit, if any. */
  async start(): Promise<void> {
    try {
      const restored = await this.deps.restore(await this.deps.loadKeys());
      if (restored) return this.signedIn(restored.session, restored.keysJson);
    } catch {
      // A seal that no longer opens is as good as signed out.
      await this.deps.forget().catch(() => undefined);
    }
    this.set({ status: "signedOut" });
  }

  async signIn(): Promise<void> {
    this.set({ status: "signingIn" });
    try {
      const keys = await this.deps.loadKeys();
      const passkey = await this.deps.getPasskey(keys);
      const { session, keysJson } = await this.deps.signInWithPasskey(keys, new RelayClient(this.deps.origin, undefined), passkey);
      await this.deps.remember(session, keysJson);
      this.signedIn(session, keysJson);
    } catch (error) {
      this.set({ status: "signedOut", error: describe(error) });
    }
  }

  async signOut(): Promise<void> {
    if (this.state.status === "signedIn") this.state.session.free();
    this.set({ status: "signedOut" });
    await this.deps.forget();
  }

  private signedIn(session: Session, keysJson: string): void {
    this.set({ status: "signedIn", session, keysJson, relay: new RelayClient(this.deps.origin, session) });
  }

  private set(state: AccountState): void {
    this.state = state;
    for (const listener of this.listeners) listener();
  }
}

function describe(error: unknown): string {
  if (error instanceof PasskeyError) return error.message;
  if (error instanceof RelayError && error.code === "not_found") {
    return "No sync account uses that passkey. Set up Encrypted Sync in the iPhone app first.";
  }
  return `Couldn't sign in: ${error instanceof Error ? error.message : String(error)}`;
}

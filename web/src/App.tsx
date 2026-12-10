import { useEffect, useSyncExternalStore } from "react";
import { Account } from "./auth/account";

export function App({ account }: { account: Account }) {
  const state = useSyncExternalStore(account.subscribe, account.snapshot, account.snapshot);
  useEffect(() => void account.start(), [account]);

  if (state.status === "signedIn") {
    return (
      <main className="placeholder">
        <h1>Srssly</h1>
        <p>Signed in to sync.</p>
        <button type="button" onClick={() => void account.signOut()}>
          Sign out
        </button>
      </main>
    );
  }
  return (
    <main className="placeholder">
      <h1>Srssly</h1>
      <p>Sign in with the passkey you made when you set up Encrypted Sync in the iPhone app.</p>
      <button type="button" disabled={state.status !== "signedOut"} onClick={() => void account.signIn()}>
        {state.status === "signingIn" ? "Signing in…" : "Sign in with a passkey"}
      </button>
      {state.status === "signedOut" && state.error && <p role="alert">{state.error}</p>}
    </main>
  );
}

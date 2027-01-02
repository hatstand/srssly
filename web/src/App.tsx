import { useEffect, useSyncExternalStore } from "react";
import { Account } from "./auth/account";
import type { Session } from "./keys";
import type { RelayClient } from "./relay/client";
import { addSubscription, changeFeedURL } from "./feeds/add";
import { loadArticlePage } from "./feeds/page";
import { removeSubscription } from "./sync/delete";
import { Home } from "./ui/Home";
import { useLibrary } from "./ui/useLibrary";

export function App({ account }: { account: Account }) {
  const state = useSyncExternalStore(account.subscribe, account.snapshot, account.snapshot);
  useEffect(() => void account.start(), [account]);

  if (state.status === "signedIn") {
    return <SignedIn session={state.session} relay={state.relay} onSignOut={() => void account.signOut()} />;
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

function SignedIn({ session, relay, onSignOut }: { session: Session; relay: RelayClient; onSignOut: () => void }) {
  const { library, sync } = useLibrary(session, relay);
  const onAdd = async (url: string) => {
    if (!library) throw new Error("Still loading.");
    const sub = await addSubscription(library.db, relay, url);
    await library.reload();
    library.onEdit();
    return sub.id;
  };
  const onChangeURL = async (id: string, url: string, signal: AbortSignal) => {
    if (!library) return;
    await changeFeedURL(library.db, relay, id, url, signal);
    await library.reload();
    library.onEdit();
  };
  const onRemove = async (id: string) => {
    if (!library) return;
    await removeSubscription(library.db, id);
    await library.reload();
    library.onEdit();
  };
  const onOpenArticle = (key: string) => void library?.loadPage(key, (article, context) => loadArticlePage(relay, article, context));
  return (
    <Home
      library={library}
      onSyncNow={async () => sync?.syncNow()}
      onSignOut={onSignOut}
      onAdd={onAdd}
      onRemove={onRemove}
      onChangeURL={onChangeURL}
      onOpenArticle={onOpenArticle}
    />
  );
}

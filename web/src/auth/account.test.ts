import { describe, expect, it } from "vitest";
import type { Keys, Session } from "../keys";
import { RelayError } from "../relay/client";
import { Account, type AccountDeps } from "./account";
import { PasskeyError } from "./passkey";

function fakes(overrides: Partial<AccountDeps> = {}) {
  const calls: string[] = [];
  const session = { accountId: "acct", free: () => calls.push("free") } as unknown as Session;
  const deps: AccountDeps = {
    origin: "https://relay.test",
    loadKeys: async () => ({}) as Keys,
    getPasskey: async () => ({ credentialId: new Uint8Array([1]), prfOutput: new Uint8Array([2]) }),
    signInWithPasskey: async () => ({ session, keysJson: "{}" }),
    remember: async (_, keysJson) => void calls.push(`remember ${keysJson}`),
    restore: async () => undefined,
    forget: async () => void calls.push("forget"),
    ...overrides,
  };
  const account = new Account(deps);
  const seen: string[] = [];
  account.subscribe(() => seen.push(account.snapshot().status));
  return { account, calls, seen, session };
}

describe("Account", () => {
  it("starts signed in from a remembered account", async () => {
    const { account } = fakes({ restore: async () => ({ session: {} as Session, keysJson: "{}" }) });
    await account.start();
    const state = account.snapshot();
    expect(state.status).toBe("signedIn");
    if (state.status === "signedIn") expect(state.relay.origin).toBe("https://relay.test");
  });

  it("forgets a seal that no longer opens", async () => {
    const { account, calls } = fakes({ restore: () => Promise.reject(new Error("decryption_failed")) });
    await account.start();
    expect(account.snapshot()).toEqual({ status: "signedOut" });
    expect(calls).toEqual(["forget"]);
  });

  it("signs in with a passkey and remembers it, then signs out", async () => {
    const { account, calls, seen } = fakes();
    await account.signIn();
    expect(seen).toEqual(["signingIn", "signedIn"]);
    expect(calls).toEqual(["remember {}"]);
    await account.signOut();
    expect(account.snapshot()).toEqual({ status: "signedOut" });
    expect(calls).toEqual(["remember {}", "free", "forget"]);
  });

  it("explains why sign-in failed", async () => {
    const notFound = fakes({ signInWithPasskey: () => Promise.reject(new RelayError(404, "not_found", "")) }).account;
    await notFound.signIn();
    expect(notFound.snapshot()).toMatchObject({ status: "signedOut", error: expect.stringContaining("iPhone app") });
    const noPrf = fakes({ getPasskey: () => Promise.reject(new PasskeyError("no_prf", "No PRF here.")) }).account;
    await noPrf.signIn();
    expect(noPrf.snapshot()).toEqual({ status: "signedOut", error: "No PRF here." });
  });
});

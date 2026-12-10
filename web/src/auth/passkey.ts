import type { Keys, Session } from "../keys";
import type { RelayClient } from "../relay/client";

/** The passkeys' relying party: the relay's own domain, shared with the iOS app. */
export const relyingParty = "srssly.purplehatstands.com";

export interface PasskeyAssertion {
  credentialId: Uint8Array<ArrayBuffer>;
  prfOutput: Uint8Array<ArrayBuffer>;
}

export class PasskeyError extends Error {
  readonly code: "cancelled" | "no_prf";
  constructor(code: PasskeyError["code"], message: string) {
    super(message);
    this.name = "PasskeyError";
    this.code = code;
  }
}

/** Asks the browser for any of this site's passkeys, evaluating the PRF that unlocks the
 *  account's root. The relay checks no assertion: only the PRF output matters. */
export async function getPasskey(keys: Keys, credentials: CredentialsContainer = navigator.credentials): Promise<PasskeyAssertion> {
  let credential: Credential | null;
  try {
    credential = await credentials.get({
      publicKey: {
        challenge: crypto.getRandomValues(new Uint8Array(32)),
        rpId: relyingParty,
        userVerification: "required",
        extensions: { prf: { eval: { first: new Uint8Array(keys.prfInput()) } } },
      },
    });
  } catch (error) {
    if (error instanceof DOMException && error.name === "NotAllowedError") {
      throw new PasskeyError("cancelled", "Sign-in was cancelled.");
    }
    throw error;
  }
  if (credential?.type !== "public-key") throw new PasskeyError("cancelled", "No passkey was chosen.");
  const passkey = credential as PublicKeyCredential;
  const first = passkey.getClientExtensionResults().prf?.results?.first;
  if (first === undefined) {
    throw new PasskeyError("no_prf", "This passkey can't unlock sync here. Try another browser or passkey provider.");
  }
  return { credentialId: new Uint8Array(passkey.rawId), prfOutput: bytes(first) };
}

/** The relay's lookup key for a passkey: base64url SHA-256 of its credential ID. */
export async function credentialHash(credentialId: Uint8Array<ArrayBuffer>): Promise<string> {
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", credentialId));
  return btoa(String.fromCharCode(...digest)).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
}

/** The key record (AccountKeys JSON) of the account a passkey belongs to.
 *  Throws the relay's `not_found` for a passkey no account uses. */
export async function keysForPasskey(relay: RelayClient, credentialId: Uint8Array<ArrayBuffer>): Promise<string> {
  const response = await relay.send(`/v1/passkeys/${await credentialHash(credentialId)}`, { signed: false });
  const body: unknown = await response.json();
  const keys = typeof body === "object" && body !== null ? (body as Record<string, unknown>)["keys"] : undefined;
  if (typeof keys !== "object" || keys === null) throw new Error("The relay's key record is malformed.");
  return JSON.stringify(keys);
}

/** Signs in with a passkey: finds its account and unlocks the root with the PRF output. */
export async function signInWithPasskey(keys: Keys, relay: RelayClient, passkey: PasskeyAssertion): Promise<{ session: Session; keysJson: string }> {
  const keysJson = await keysForPasskey(relay, passkey.credentialId);
  return { session: keys.unlockWithPasskey(keysJson, passkey.credentialId, passkey.prfOutput), keysJson };
}

function bytes(source: BufferSource): Uint8Array<ArrayBuffer> {
  const view = ArrayBuffer.isView(source) ? new Uint8Array(source.buffer, source.byteOffset, source.byteLength) : new Uint8Array(source);
  return new Uint8Array(view);
}

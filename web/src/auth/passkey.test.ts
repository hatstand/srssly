import { describe, expect, it } from "vitest";
import type { Keys } from "../keys";
import { RelayClient } from "../relay/client";
import { credentialHash, getPasskey, keysForPasskey, relyingParty } from "./passkey";

const keys = { prfInput: () => new TextEncoder().encode("prf-input") } as unknown as Keys;

function credentials(answer: () => Promise<unknown>) {
  const asked: CredentialRequestOptions[] = [];
  const container = {
    get: (options: CredentialRequestOptions) => {
      asked.push(options);
      return answer();
    },
  } as unknown as CredentialsContainer;
  return { asked, container };
}

const passkey = (prf: unknown) => ({
  type: "public-key",
  rawId: new Uint8Array([1, 2, 3]).buffer,
  getClientExtensionResults: () => prf,
});

describe("getPasskey", () => {
  it("asks for this site's passkeys with the PRF input and returns the PRF output", async () => {
    const { asked, container } = credentials(async () => passkey({ prf: { results: { first: new Uint8Array([9, 9]).buffer } } }));
    const result = await getPasskey(keys, container);
    expect(result).toEqual({ credentialId: new Uint8Array([1, 2, 3]), prfOutput: new Uint8Array([9, 9]) });
    const options = asked[0]!.publicKey!;
    expect(options.rpId).toBe(relyingParty);
    expect(options.userVerification).toBe("required");
    expect(new TextDecoder().decode(options.extensions?.prf?.eval?.first)).toBe("prf-input");
  });

  it("explains a passkey without PRF, and a cancelled prompt", async () => {
    await expect(getPasskey(keys, credentials(async () => passkey({})).container)).rejects.toMatchObject({ code: "no_prf" });
    const cancelled = credentials(() => Promise.reject(new DOMException("no", "NotAllowedError")));
    await expect(getPasskey(keys, cancelled.container)).rejects.toMatchObject({ code: "cancelled" });
    await expect(getPasskey(keys, credentials(async () => null).container)).rejects.toMatchObject({ code: "cancelled" });
  });
});

describe("keysForPasskey", () => {
  const relay = (response: Response, sent: Request[]) =>
    new RelayClient("https://relay.test", undefined, async (input, init) => {
      sent.push(new Request(input, init));
      return response;
    });

  it("looks the passkey up by the hash of its credential ID, unsigned", async () => {
    // Matches srssly-keys' CredentialIdHash: base64url SHA-256, no padding.
    expect(await credentialHash(new Uint8Array([1, 2, 3]))).toBe("A5BYxvLAy0ksUzsKTRTvd8wPeKvMztUofYShogEc-4E");
    const sent: Request[] = [];
    const body = { account: "a", revision: 3, keys: { version: 4, epoch: 1 } };
    const keysJson = await keysForPasskey(relay(Response.json(body), sent), new Uint8Array([1, 2, 3]));
    expect(new URL(sent[0]!.url).pathname).toBe("/v1/passkeys/A5BYxvLAy0ksUzsKTRTvd8wPeKvMztUofYShogEc-4E");
    expect(sent[0]!.headers.has("Srssly-Signature")).toBe(false);
    expect(JSON.parse(keysJson)).toEqual({ version: 4, epoch: 1 });
  });

  it("passes on not_found for a passkey no account uses", async () => {
    const missing = Response.json({ error: "not_found", message: "" }, { status: 404 });
    await expect(keysForPasskey(relay(missing, []), new Uint8Array([1]))).rejects.toMatchObject({ code: "not_found" });
  });
});

import { describe, expect, it } from "vitest";
import type { SignedHeaders } from "../keys";
import { RelayClient, RelayError, type RelaySigner } from "./client";

interface Signed {
  method: string;
  origin: string;
  pathAndQuery: string;
  body: string;
  time: bigint;
}

function fakeSigner(log: Signed[]): RelaySigner {
  return {
    signRequest(method, origin, pathAndQuery, body, time) {
      log.push({ method, origin, pathAndQuery, body: new TextDecoder().decode(body), time });
      const headers = { account: "acct", time: time.toString(), nonce: `n${log.length}`, signature: "sig", free() {} };
      return headers as unknown as SignedHeaders;
    },
  };
}

function relay(responses: Response[]) {
  const sent: Request[] = [];
  const transport: typeof fetch = async (input, init) => {
    sent.push(new Request(input, init));
    const next = responses.shift();
    if (next === undefined) throw new Error("no more responses");
    return next;
  };
  return { sent, transport };
}

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status });
const origin = "https://relay.test";
const nowMs = () => 1_700_000_000_500;

describe("RelayClient", () => {
  it("signs the method, origin, path, body and time it sends", async () => {
    const log: Signed[] = [];
    const { sent, transport } = relay([json(200, { ok: true })]);
    const client = new RelayClient(origin, fakeSigner(log), transport, nowMs);
    const body = new TextEncoder().encode('{"a":1}');
    await client.send("/v1/records", { method: "POST", body });
    expect(log).toEqual([{ method: "POST", origin, pathAndQuery: "/v1/records", body: '{"a":1}', time: 1_700_000_000n }]);
    const request = sent[0]!;
    expect(request.url).toBe("https://relay.test/v1/records");
    expect(request.headers.get("Srssly-Time")).toBe("1700000000");
    expect(request.headers.get("Srssly-Nonce")).toBe("n1");
    expect(request.headers.get("Content-Type")).toBe("application/json");
    expect(await request.text()).toBe('{"a":1}');
  });

  it("retries once on clock_skew with the relay's clock, and keeps the offset", async () => {
    const log: Signed[] = [];
    const skew = json(401, { error: "clock_skew", message: "", server_time: 1_700_000_100 });
    const { transport } = relay([skew, json(200, {}), json(200, {})]);
    const client = new RelayClient(origin, fakeSigner(log), transport, nowMs);
    await client.send("/v1/changes");
    await client.send("/v1/changes");
    expect(log.map((s) => s.time)).toEqual([1_700_000_000n, 1_700_000_100n, 1_700_000_100n]);
  });

  it("throws the relay's error code", async () => {
    const { transport } = relay([
      json(401, { error: "clock_skew", message: "", server_time: 1 }),
      json(401, { error: "clock_skew", message: "", server_time: 1 }),
      new Response("Bad Gateway", { status: 502 }),
    ]);
    const client = new RelayClient(origin, fakeSigner([]), transport, nowMs);
    await expect(client.send("/v1/changes")).rejects.toMatchObject({ status: 401, code: "clock_skew" });
    await expect(client.send("/v1/changes")).rejects.toMatchObject({ status: 502, code: "http_502" });
  });

  it("sends unsigned requests without a session, and refuses signed ones", async () => {
    const { sent, transport } = relay([json(200, {})]);
    const client = new RelayClient(origin, undefined, transport, nowMs);
    await client.send("/v1/passkeys/abc", { signed: false });
    expect(sent[0]!.headers.has("Srssly-Signature")).toBe(false);
    const refused = client.send("/v1/changes");
    await expect(refused).rejects.toBeInstanceOf(RelayError);
    await expect(refused).rejects.toMatchObject({ code: "unauthorized" });
  });

  it("leaves a site's 401 from the feed proxy alone", async () => {
    const log: Signed[] = [];
    const site = new Response('{"error":"clock_skew","server_time":1}', {
      status: 401,
      headers: { "Srssly-Upstream-Status": "401" },
    });
    const { transport } = relay([site]);
    const response = await new RelayClient(origin, fakeSigner(log), transport, nowMs).request("/v1/fetch?url=x");
    expect(response.status).toBe(401);
    expect(log).toHaveLength(1);
  });
});

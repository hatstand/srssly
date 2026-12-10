import type { SignedHeaders } from "../keys";

/** Signs relay requests: the signed-in key core Session. */
export interface RelaySigner {
  signRequest(method: string, origin: string, pathAndQuery: string, body: Uint8Array, time: bigint): SignedHeaders;
}

/** A non-2xx answer from the relay (docs/sync-protocol.md, "Error codes"). */
export class RelayError extends Error {
  readonly status: number;
  /** Stable: act on this, never on `message`. */
  readonly code: string;
  /** The relay's clock in seconds, sent with `clock_skew`. */
  readonly serverTimeS: number | undefined;

  constructor(status: number, code: string, message: string, serverTimeS?: number) {
    super(message || code);
    this.name = "RelayError";
    this.status = status;
    this.code = code;
    this.serverTimeS = serverTimeS;
  }

  static async from(response: Response): Promise<RelayError> {
    let body: unknown;
    try {
      body = await response.json();
    } catch {
      body = undefined;
    }
    const fields = typeof body === "object" && body !== null ? (body as Record<string, unknown>) : {};
    const code = typeof fields["error"] === "string" ? fields["error"] : `http_${response.status}`;
    const message = typeof fields["message"] === "string" ? fields["message"] : "";
    const serverTime = typeof fields["server_time"] === "number" ? fields["server_time"] : undefined;
    return new RelayError(response.status, code, message, serverTime);
  }
}

export interface RelayRequest {
  method?: string;
  body?: Uint8Array<ArrayBuffer>;
  signed?: boolean;
  headers?: Record<string, string>;
}

/** HTTP to the sync relay: request signing and clock correction. */
export class RelayClient {
  /** Seconds to add to this device's clock to get the relay's. */
  private clockOffsetS = 0;

  readonly origin: string;
  private readonly signer: RelaySigner | undefined;
  private readonly transport: typeof fetch;
  private readonly nowMs: () => number;

  constructor(
    origin: string,
    signer: RelaySigner | undefined,
    transport: typeof fetch = (input, init) => fetch(input, init),
    nowMs: () => number = Date.now,
  ) {
    this.origin = origin;
    this.signer = signer;
    this.transport = transport;
    this.nowMs = nowMs;
  }

  /** Sends one request and returns the response whatever its status. A signed request
   *  refused with `clock_skew` is signed again, once, with the relay's time. */
  async request(pathAndQuery: string, options: RelayRequest = {}): Promise<Response> {
    const response = await this.attempt(pathAndQuery, options);
    // A site's own 401 through the feed proxy carries Srssly-Upstream-Status.
    if (response.status !== 401 || options.signed === false || response.headers.has("Srssly-Upstream-Status")) {
      return response;
    }
    const error = await RelayError.from(response.clone());
    if (error.code !== "clock_skew" || error.serverTimeS === undefined) return response;
    this.clockOffsetS = error.serverTimeS - Math.floor(this.nowMs() / 1000);
    return this.attempt(pathAndQuery, options);
  }

  /** Like `request`, but a non-2xx answer throws its RelayError. */
  async send(pathAndQuery: string, options: RelayRequest = {}): Promise<Response> {
    const response = await this.request(pathAndQuery, options);
    if (!response.ok) throw await RelayError.from(response);
    return response;
  }

  private async attempt(pathAndQuery: string, options: RelayRequest): Promise<Response> {
    const method = options.method ?? "GET";
    const body = options.body;
    const headers = new Headers(options.headers);
    if (body !== undefined) headers.set("Content-Type", "application/json");
    if (options.signed !== false) {
      if (this.signer === undefined) throw new RelayError(401, "unauthorized", "not signed in");
      const timeS = Math.max(0, Math.floor(this.nowMs() / 1000) + this.clockOffsetS);
      const signed = this.signer.signRequest(method, this.origin, pathAndQuery, body ?? new Uint8Array(), BigInt(timeS));
      try {
        headers.set("Srssly-Account", signed.account);
        headers.set("Srssly-Time", signed.time);
        headers.set("Srssly-Nonce", signed.nonce);
        headers.set("Srssly-Signature", signed.signature);
      } finally {
        signed.free();
      }
    }
    const init: RequestInit = { method, headers, cache: "no-store" };
    if (body !== undefined) init.body = body;
    return this.transport(this.origin + pathAndQuery, init);
  }
}

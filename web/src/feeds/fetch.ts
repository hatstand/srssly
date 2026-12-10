import { RelayError, type RelayClient } from "../relay/client";

/** Conditional-GET validators from the last fetch. */
export interface Validators {
  etag?: string;
  lastModified?: string;
}

export type FetchResult =
  | { status: "notModified"; validators: Validators }
  | {
      status: "ok";
      text: string;
      contentType: string;
      finalURL: string;
      /** Set when the URL moved permanently: store it as the feed's new URL. */
      permanentURL?: string;
      validators: Validators;
    };

/** The site answered with an error status. */
export class FetchError extends Error {
  readonly status: number;
  /** The error page's body: some sites (SMBC) serve real pages as 500s. */
  readonly body: string;
  constructor(status: number, body: string) {
    super(`HTTP ${status}`);
    this.name = "FetchError";
    this.status = status;
    this.body = body;
  }
}

/** Decodes with the HTTP charset, else the XML prolog's encoding, else UTF-8. */
export function decode(bytes: ArrayBuffer, contentType: string): string {
  const header = /charset=["']?([\w-]+)/i.exec(contentType)?.[1];
  const head = new TextDecoder("latin1").decode(bytes.slice(0, 200));
  const prolog = /^\s*<\?xml[^>]*encoding=["']([\w-]+)["']/i.exec(head)?.[1];
  for (const label of [header, prolog]) {
    if (!label) continue;
    try {
      return new TextDecoder(label).decode(bytes);
    } catch {
      // An unknown label: try the next.
    }
  }
  return new TextDecoder().decode(bytes);
}

/** Fetches a feed or page through the relay's proxy (GET /v1/fetch). Throws a
 *  FetchError for the site's error statuses and a RelayError for the relay's own. */
export async function fetchViaRelay(
  relay: RelayClient,
  url: string,
  validators: Validators = {},
): Promise<FetchResult> {
  const headers: Record<string, string> = {};
  if (validators.etag) headers["If-None-Match"] = validators.etag;
  if (validators.lastModified) headers["If-Modified-Since"] = validators.lastModified;
  const response = await relay.request(`/v1/fetch?${new URLSearchParams({ url })}`, { headers });
  // Without this header the answer is the relay's, not the site's.
  if (!response.headers.has("Srssly-Upstream-Status")) {
    if (!response.ok) throw await RelayError.from(response);
  }
  const etag = response.headers.get("ETag");
  const lastModified = response.headers.get("Last-Modified");
  const next: Validators = { ...(etag ? { etag } : {}), ...(lastModified ? { lastModified } : {}) };
  if (response.status === 304) return { status: "notModified", validators: { ...validators, ...next } };
  const contentType = response.headers.get("Content-Type") ?? "";
  const text = decode(await response.arrayBuffer(), contentType);
  if (!response.ok) throw new FetchError(response.status, text);
  const permanentURL = response.headers.get("Srssly-Permanent-Url");
  return {
    status: "ok",
    text,
    contentType,
    finalURL: response.headers.get("Srssly-Final-Url") ?? url,
    ...(permanentURL ? { permanentURL } : {}),
    validators: next,
  };
}

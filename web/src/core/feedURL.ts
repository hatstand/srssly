/** Srssly's UUIDv5 namespace for feed URLs (`FeedURL.namespace` in Swift). */
const FEED_NAMESPACE = "3b0f6f1e-6a3c-5d2b-9a57-5352535353c1";

// scheme : [// authority] path [? query] [# fragment], taken from the raw string (like
// Foundation's URLComponents) rather than WHATWG URL, which normalizes paths and would
// give different keys from the iOS app.
const URL_PARTS = /^([a-zA-Z][a-zA-Z0-9+.-]*):(?:\/\/([^/?#]*))?([^?#]*)(?:\?([^#]*))?(?:#.*)?$/s;

/** A canonical string for spotting the same feed under two URLs, such as
 *  `http://www.popehat.com/feed/` and `https://popehat.com/feed`: no scheme, `www.`,
 *  default port, fragment or trailing slash. A port of `FeedURL.canonicalKey`. */
export function canonicalKey(url: string): string {
  const parts = URL_PARTS.exec(url);
  if (!parts) return url;
  const authority = parts[2] ?? "";
  let path = parts[3] ?? "";
  const query = parts[4];
  const hostPort = authority.slice(authority.lastIndexOf("@") + 1);
  const hostMatch = /^(\[[^\]]*\]|[^:]*)(?::(\d*))?$/.exec(hostPort);
  let host = (hostMatch?.[1] ?? hostPort).toLowerCase();
  const port = hostMatch?.[2] ? Number(hostMatch[2]) : undefined;
  if (host.startsWith("www.")) host = host.slice(4);
  if (port !== undefined && port !== 80 && port !== 443) host += `:${port}`;
  while (path.length > 1 && path.endsWith("/")) path = path.slice(0, -1);
  if (path === "/") path = "";
  return host + path + (query === undefined ? "" : `?${query}`);
}

/** RFC 4122 version 5 (SHA-1, name-based) UUID, lower case, as `FeedURL.uuidV5`. */
export async function uuidV5(namespace: string, name: string): Promise<string> {
  const ns = namespace.replaceAll("-", "").match(/../g)?.map((h) => parseInt(h, 16)) ?? [];
  const data = new Uint8Array([...ns, ...new TextEncoder().encode(name)]);
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-1", data)).slice(0, 16);
  hash[6] = ((hash[6] ?? 0) & 0x0f) | 0x50;
  hash[8] = ((hash[8] ?? 0) & 0x3f) | 0x80;
  const hex = [...hash].map((b) => b.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

/** The subscription ID for a feed, the same on every device that subscribes to it. */
export const subscriptionID = (url: string): Promise<string> => uuidV5(FEED_NAMESPACE, canonicalKey(url));

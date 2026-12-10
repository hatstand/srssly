export interface ArticleIdentity {
  guid?: string | undefined;
  link?: string | undefined;
  title?: string | undefined;
  /** Published, else updated. */
  date?: Date | undefined;
}

const nonEmpty = (s: string | undefined): string | undefined => s?.trim() || undefined;

/** An article's key, `<subscription UUID>:<32 hex digits>`: exactly `ArticleKey.make` on
 *  iOS, so read and starred state means the same article everywhere. Identity is the guid,
 *  else the link, else the title and date. */
export async function articleKey(subscriptionID: string, item: ArticleIdentity): Promise<string> {
  const guid = nonEmpty(item.guid);
  const link = nonEmpty(item.link);
  let identity: string;
  if (guid !== undefined) identity = `g:${guid}`;
  else if (link !== undefined) identity = `l:${link}`;
  else identity = `t:${item.title ?? ""}|${item.date ? Math.trunc(item.date.getTime() / 1000) : ""}`;
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(identity)));
  const hex = [...digest.slice(0, 16)].map((b) => b.toString(16).padStart(2, "0")).join("");
  return `${subscriptionID.toLowerCase()}:${hex}`;
}

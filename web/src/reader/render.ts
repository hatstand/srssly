import DOMPurify from "dompurify";
import { resolveURL } from "../feeds/url";
import type { PageImage } from "../sites";
import type { Article } from "../store/model";

const FORBID_TAGS = ["style", "iframe", "frame", "frameset", "object", "embed", "form", "input", "button", "textarea", "select", "link", "meta", "base"];

/** The article's HTML made safe to show: DOMPurify removes scripts, handlers and styles;
 *  links open in a new tab; URLs resolve against the article and http images load over
 *  https (the page allows no others); images lazy-load without a referrer; image
 *  enclosures the content leaves out are added at the end; and bonus images go behind a
 *  red button, like SMBC's own. */
export function renderArticle(article: Article, siteURL?: string, showsImageTitles = false): string {
  const base = article.link ?? siteURL;
  const fragment = DOMPurify.sanitize(article.extractedHTML ?? article.contentHTML ?? article.summaryHTML ?? "", {
    RETURN_DOM_FRAGMENT: true,
    FORBID_TAGS,
    FORBID_ATTR: ["style", "class", "id", "width", "height"],
    ALLOW_DATA_ATTR: false,
  });
  const doc = fragment?.ownerDocument;
  if (!fragment || !doc) return "";
  // Image title text that is part of the joke (xkcd, SMBC), shown as a caption since
  // touch screens can't hover.
  const hoverText = showsImageTitles;

  for (const a of Array.from(fragment.querySelectorAll("a[href]"))) {
    const href = resolveURL(a.getAttribute("href"), base);
    if (href && /^https?:/i.test(href)) {
      a.setAttribute("href", href);
      a.setAttribute("target", "_blank");
      a.setAttribute("rel", "noopener noreferrer");
    } else {
      a.removeAttribute("href");
    }
  }

  const shown = new Set<string>();
  const prepare = (img: HTMLImageElement, src: string) => {
    img.setAttribute("src", src);
    img.removeAttribute("srcset");
    img.setAttribute("loading", "lazy");
    img.setAttribute("decoding", "async");
    img.setAttribute("referrerpolicy", "no-referrer");
    shown.add(src);
  };
  for (const img of Array.from(fragment.querySelectorAll("img"))) {
    const src = https(resolveURL(img.getAttribute("src") ?? img.getAttribute("data-src"), base));
    if (src === undefined) {
      img.remove();
      continue;
    }
    prepare(img, src);
    const title = img.getAttribute("title")?.trim();
    if (hoverText && title) img.after(caption(doc, title));
  }
  for (const enclosure of article.enclosures) {
    const src = https(enclosure.url);
    if (src === undefined || shown.has(src) || !enclosure.mimeType?.startsWith("image/")) continue;
    const img = doc.createElement("img");
    img.alt = "";
    prepare(img, src);
    fragment.append(img);
  }
  const bonus = (article.bonusImages ?? []).filter((image) => {
    const src = https(image.url);
    return src !== undefined && !shown.has(src);
  });
  if (bonus.length > 0 && article.bonusVisible) {
    for (const image of bonus) fragment.append(figure(doc, image, prepare, hoverText));
  } else if (bonus.length > 0) {
    // <details> opens and closes without any script of ours.
    const details = doc.createElement("details");
    details.className = "srssly-bonus";
    const summary = doc.createElement("summary");
    summary.setAttribute("aria-label", "Bonus panel");
    summary.title = "Bonus panel";
    details.append(summary);
    for (const image of bonus) details.append(figure(doc, image, prepare, hoverText));
    fragment.append(details);
  }

  const container = doc.createElement("div");
  container.append(fragment);
  return container.innerHTML;
}

function https(url: string | undefined): string | undefined {
  if (url === undefined) return undefined;
  if (/^https:/i.test(url)) return url;
  if (/^http:/i.test(url)) return `https:${url.slice(5)}`;
  return /^data:image\//i.test(url) ? url : undefined;
}

function figure(doc: Document, image: PageImage, prepare: (img: HTMLImageElement, src: string) => void, hoverText: boolean) {
  const figure = doc.createElement("figure");
  const img = doc.createElement("img");
  img.alt = image.alt ?? "";
  prepare(img, https(image.url)!);
  figure.append(img);
  if (hoverText && image.title) figure.append(caption(doc, image.title));
  return figure;
}

function caption(doc: Document, text: string): HTMLElement {
  const p = doc.createElement("p");
  p.className = "srssly-hover-text";
  p.textContent = text;
  return p;
}

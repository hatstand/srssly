// The per-feed logic shared with iOS (rust/srssly-content-wasm), built by
// `npm run wasm`. It holds an HTML parser, so it is several times the key
// core's size: it loads on first use (an article that needs its page), not
// with the app.
import type * as content from "./pkg/srssly_content_wasm.js";

export type Content = typeof content;
export type { ExtractedArticle, PageImage } from "./pkg/srssly_content_wasm.js";

let ready: Promise<Content> | undefined;

export function loadContent(): Promise<Content> {
  ready ??= import("./pkg/srssly_content_wasm.js").then(async (module) => {
    await module.default();
    return module;
  });
  return ready;
}

# Srssly web

A browser client for Srssly. The sync relay (`rust/srssly-relay`) serves
the built files from `dist/` on its own origin, next to the sync API and
the feed proxy (`GET /v1/fetch`), so the app needs no other server.

Vite, React and TypeScript with `strict` plus the stricter extras
(`noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`, …). The
relay's content security policy allows only the app's own scripts and
styles: no inline scripts or styles, no third-party hosts.

The key core (`rust/srssly-keys-wasm`) runs in the browser as WebAssembly,
so the web app unlocks, signs and decrypts exactly as iOS does. So does the
per-feed logic shared with iOS (`rust/srssly-content-wasm`: article
extraction, offline-mode detection), as a separate module loaded only when
an article needs its page. Build them once, and again after changing the
Rust (needs rustup):

```sh
cd web
scripts/install-wasm-bindgen.sh   # the wasm-bindgen CLI matching Cargo.lock
npm run wasm                      # src/keys/pkg and src/content/pkg, not checked in
```

```sh
cd web
npm install
npm run dev        # http://localhost:5173
npm test           # vitest
npm run typecheck
npm run build      # dist/
```

The app routes with the URL fragment (`#/…`), so the relay needs no
fallback page.

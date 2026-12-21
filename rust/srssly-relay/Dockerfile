# The relay as a static musl binary on an empty image, with the built web client beside it.
# Build from rust/, naming web/ and sites/ (the site scripts it imports) as contexts:
#   docker build -f srssly-relay/Dockerfile --build-context web=../web --build-context sites=../sites -t srssly-relay .

# The key core and per-feed logic as WebAssembly for the web client.
FROM docker.io/library/rust:1.97.0-alpine AS keys
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY --from=web scripts /web/scripts
COPY . .
RUN SRSSLY_RUST_DIR=/src /web/scripts/install-wasm-bindgen.sh /usr/local/bin \
    && SRSSLY_RUST_DIR=/src /web/scripts/build-wasm.sh

FROM docker.io/library/node:22-alpine AS app
WORKDIR /web
COPY --from=web package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY --from=web index.html tsconfig.json tsconfig.app.json tsconfig.node.json tsconfig.test.json vite.config.ts ./
COPY --from=web src src
COPY --from=web public public
COPY --from=sites . /sites
COPY --from=keys /web/src/keys/pkg src/keys/pkg
COPY --from=keys /web/src/content/pkg src/content/pkg
RUN npm run build

FROM docker.io/library/rust:1.97.0-alpine AS build
RUN apk add --no-cache musl-dev ca-certificates
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p srssly-relay \
    && mkdir /data && chown 65534:65534 /data

FROM scratch
COPY --from=build /src/target/release/srssly-relay /srssly-relay
# Root certificates for the feed proxy's HTTPS fetches.
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
# A new named volume copies this directory, owner included.
COPY --from=build --chown=65534:65534 /data /data
COPY --from=app /web/dist /web
USER 65534:65534
ENV SRSSLY_LISTEN=0.0.0.0:8080 SRSSLY_DATABASE=/data/relay.db SRSSLY_WEB_DIR=/web
EXPOSE 8080
ENTRYPOINT ["/srssly-relay"]

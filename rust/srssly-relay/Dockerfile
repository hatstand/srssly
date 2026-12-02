# The relay as a static musl binary on an empty image. Build from rust/:
#   docker build -f srssly-relay/Dockerfile -t srssly-relay .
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
USER 65534:65534
ENV SRSSLY_LISTEN=0.0.0.0:8080 SRSSLY_DATABASE=/data/relay.db
EXPOSE 8080
ENTRYPOINT ["/srssly-relay"]

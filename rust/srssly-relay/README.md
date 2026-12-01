# srssly-relay

The sync relay: it stores each account's key record and encrypted sync records, and sees
nothing else. The wire protocol is [`docs/sync-protocol.md`](../../docs/sync-protocol.md).

## Settings

Each variable is also a flag (`SRSSLY_TRUSTED_PROXIES` is `--trusted-proxies`); `srssly-relay --help` lists them.

| Variable | Default | |
| --- | --- | --- |
| `SRSSLY_ORIGIN` | required | Public origin, e.g. `https://srssly.purplehatstands.com`. Signatures cover it. |
| `SRSSLY_LISTEN` | `0.0.0.0:8080` | |
| `SRSSLY_DATABASE` | `srssly-relay.db` (`/data/relay.db` in the image) | SQLite, WAL mode. |
| `SRSSLY_REGISTRATION` | `closed` | `open`, `invite` or `closed`. |
| `SRSSLY_TRUSTED_PROXIES` | none | IPs or CIDRs whose `X-Forwarded-For` names the client. |

`srssly-relay invite` prints a single-use sign-up token for `invite` mode (on marvin:
`docker compose run --rm --no-deps relay invite`); the app sends it as `"invite"`.

`srssly-relay new-generation` changes the store generation and exits: run it after restoring
a backup, so every device fetches from scratch and merges instead of trusting old cursors.

## On marvin

The relay runs as its own compose stack, [`deploy/compose.yaml`](deploy/compose.yaml), on the
`edge` network under the alias `srssly-relay`, behind
[hatstand/marvin-edge](https://github.com/hatstand/marvin-edge)'s Caddy. Its port isn't
published. It needs marvin-edge's block for `srssly.purplehatstands.com` and DNS for that name
pointing at marvin.

```bash
git clone https://github.com/hatstand/srssly ~/srssly
cd ~/srssly/rust/srssly-relay/deploy
echo SRSSLY_REGISTRATION=open > .env    # while testing
docker compose up -d --build
curl -s https://srssly.purplehatstands.com/healthz
```

To update: `git pull`, then `docker compose up -d --build`. A restart drops in-flight requests
only; clients retry.

### Backups

Litestream streams the database to an S3-compatible bucket. Add to `.env`:

```bash
LITESTREAM_REPLICA_URL=s3://<bucket>/srssly-relay
LITESTREAM_ACCESS_KEY_ID=...
LITESTREAM_SECRET_ACCESS_KEY=...
```

and start with `docker compose --profile backup up -d --build`.

To restore: stop the stack, restore into the volume, bump the generation, start again.

```bash
docker compose --profile backup down
docker compose run --rm --no-deps --entrypoint litestream litestream \
  restore -config /etc/litestream.yml -if-replica-exists /data/relay.db
docker compose run --rm --no-deps relay new-generation
docker compose --profile backup up -d
```

`restore` refuses to overwrite an existing database; move the old volume aside first if it's
there.

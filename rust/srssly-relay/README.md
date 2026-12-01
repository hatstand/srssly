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

`srssly-relay invite` prints a single-use sign-up token for `invite` mode (on marvin, in
`/srv/srssly/rust/srssly-relay/deploy`: `docker compose run --rm --no-deps relay invite`); the app sends it as `"invite"`.

`srssly-relay new-generation` changes the store generation and exits: run it after restoring
a backup, so every device fetches from scratch and merges instead of trusting old cursors.

## On marvin

The relay runs as its own compose stack, [`deploy/compose.yaml`](deploy/compose.yaml), on the
`edge` network under the alias `srssly-relay`, behind
[hatstand/marvin-edge](https://github.com/hatstand/marvin-edge)'s Caddy. Its port isn't
published. It needs marvin-edge's block for `srssly.purplehatstands.com` and DNS for that name
pointing at marvin.

### Deploying to marvin

Every push to `main` that touches `rust/` runs
[`relay-deploy.yml`](../../.github/workflows/relay-deploy.yml), the same way triptych and
marvin-edge deploy:

1. **checks**: the Rust workflow.
2. **image**: builds the Dockerfile and pushes `ghcr.io/hatstand/srssly-relay:<sha>` (and `:main`).
3. **deploy**: joins the tailnet as an ephemeral `tag:ci` node through Tailscale workload identity
   federation and runs `tailscale ssh srssly-deploy@marvin <sha>`. That user's login shell is
   [`deploy/srssly-deploy`](deploy/srssly-deploy): it checks out that commit in `/srv/srssly`,
   pulls the image, recreates the stack and waits for `/healthz` on the edge network.

The restart takes a second or so, and the edge's Caddy holds requests meanwhile. Rolling back is
a revert PR, or `tailscale ssh srssly-deploy@marvin <older sha>` from a tailnet device.

#### One-time setup

**Tailscale**: add `srssly-deploy` to the `tag:ci` → `tag:marvin` SSH rule's `users` and to its
`sshTests` `accept` list (see triptych's `deploy/README.md`). Then Trust credentials →
**Credential** → **OpenID Connect** → issuer **GitHub**, subject
`repo:hatstand@314491/srssly@1470348203:environment:marvin` (Tailscale shows the subject it
received if this doesn't match), scope **Auth Keys (write)**, tag `tag:ci`.

**GitHub**: Environments → `marvin` → deployment branches: `main` only, with the variables
`TS_OAUTH_CLIENT_ID` and `TS_AUDIENCE`. After the first image build, make the `srssly-relay`
package **Public** so marvin pulls without logging in.

**marvin**:

```bash
sudo install -m 0755 rust/srssly-relay/deploy/srssly-deploy /usr/local/bin/srssly-deploy
echo /usr/local/bin/srssly-deploy | sudo tee -a /etc/shells
sudo useradd --system --create-home --shell /usr/local/bin/srssly-deploy --groups docker srssly-deploy
sudo git clone https://github.com/hatstand/srssly /srv/srssly
echo SRSSLY_REGISTRATION=closed | sudo tee /srv/srssly/rust/srssly-relay/deploy/.env
sudo chown -R srssly-deploy: /srv/srssly
```

Reinstall the shell whenever `deploy/srssly-deploy` changes, because the login shell is a copy of
the script, not the checkout. Then re-run the workflow from the Actions tab, and check
`curl -s https://srssly.purplehatstands.com/healthz`.

### Backups

Litestream streams the database to an S3-compatible bucket. Add to `.env`:

```bash
LITESTREAM_REPLICA_URL=s3://<bucket>/srssly-relay
LITESTREAM_ACCESS_KEY_ID=...
LITESTREAM_SECRET_ACCESS_KEY=...
```

and `COMPOSE_PROFILES=backup`, then redeploy.

To restore: stop the stack, restore into the volume, bump the generation, start again (in
`/srv/srssly/rust/srssly-relay/deploy`, as root or `sudo -u srssly-deploy`).

```bash
docker compose --profile backup down
docker compose run --rm --no-deps --entrypoint litestream litestream \
  restore -config /etc/litestream.yml -if-replica-exists /data/relay.db
docker compose run --rm --no-deps relay new-generation
docker compose --profile backup up -d
```

`restore` refuses to overwrite an existing database; move the old volume aside first if it's
there.

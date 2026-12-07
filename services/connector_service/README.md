# connector_service: configuration and running locally

The binary's guide is [AGENTS.md](AGENTS.md).

## Configuration

Stable URLs are typed in `service_urls`, never env vars:
`ConnectorPublicUrl` (public origin; local `http://localhost:18080`, the
callback registered for local development), `ConnectorLegacyPublicUrl` (an
alias origin when it differs: dev's `connect-dev.macro.com`, holding the
callback for `slack`), `ConnectorHostedUrl` (where the hosted page is
linked; the public origin everywhere, overridden only for the local testing
below), `AppServiceUrl` (the only callback origin) and
`ConnectorEventsUrl` (cognition's public `POST /connectors/events`, where
the signed connection events go; see [AGENTS.md](AGENTS.md)). Override one with `OVERRIDE_<NAME>`
in the process environment.

| Variable | Required | Meaning |
| --- | --- | --- |
| `ENVIRONMENT` | no (prod) | `local`, `dev`, `prod` |
| `PORT` / `PUBLIC_PORT` | no (8080 / 18080) | private API / public pages; must differ |
| `CONNECTOR_DATABASE_URL` | yes | the connector's own Postgres (secret) |
| `CONNECTOR_KMS_KEY_ID` | yes | the vault's KMS key ID, ARN or alias |
| `CONNECTOR_EVENTS_SIGNING_SECRET` | yes | the HMAC key the event webhooks to Macro are signed with (secret); the deploy generates it and writes the same value to the harness's Doppler. Locally `run.sh` sets the local Macro stack's value |
| `CONNECTOR_SECRET_IDS` | hosted | JSON array of Secrets Manager IDs (`connector_outbound::secrets`) |
| `CONNECTOR_LOCAL_SECRETS_FILE` | local only | the same JSON from a file; refused unless `ENVIRONMENT=local`, never a fallback |
| `CONNECTOR_CIMD_PARTITIONS` | no | JSON array of 32-hex per-customer CIMD partitions |
| `CONNECTOR_SESSION_PREFIX` | no | what every session ID and OAuth `state` starts with (1–32 of `A-Z a-z 0-9 _ -`) |
| `CONNECTOR_CALLBACK_FORWARD` | local and dev | `<key>:<port>` of dev's callback forward (below): every OAuth `state` starts `fwd.<key>.<port>.`; dev's deployment uses `connectordev:443`; refused in prod |
| `CONNECTOR_EXTRA_CALLBACK_ORIGINS` | local and dev | JSON array of bare origins (`https://host[:port]`; `http` only locally or on localhost) a connect may return the browser to besides `AppServiceUrl`, e.g. a local Macro stack, or its loopback recorder, against dev's deployment; refused in prod |
| `CONNECTOR_TOKEN_ISSUER`, `CONNECTOR_TOKEN_AUDIENCE` | yes | the connector token's `iss` and `aud` (`connector_token`), as Macro mints it: locally `local` and `connector-service-local`; dev and prod the authentication service's issuer and `connector-service-dev` / `-prod` |
| `CONNECTOR_TOKEN_PUBLIC_KEYS` | yes | JSON array of `{kid, pem}` P-256 public keys the token is verified with; a `devtest-` kid (a dev test key for local stacks against deployed dev) verifies only test users (`macro|<name>@example.com`) and is refused in prod |
| `LOCAL_AWS_URL` | local only | LocalStack (`macro_aws_config`); refused unless local |

Callers send a connector token (`crates/connector/connector_token`): ES256,
`aud` = this deployment, at most 300 s, optionally `agent_id`,
`agent_session_id` and `routine_id` (the audit records agent, routine and
`jti`); Macro session and API tokens are refused. To rotate: add the new
`{kid, pem}` to `CONNECTOR_TOKEN_PUBLIC_KEYS`, switch the signer, then drop
the old key.

Tuning, with defaults: `DATABASE_MAX_CONNECTIONS` 10,
`REFRESH_LOCK_MAX_CONNECTIONS` 20 (the lock's own pool: one per connection
refreshing at once), `SESSION_TTL_SECS` 600, `REFRESH_EARLY_SECS` 120,
`REFRESH_INTERVAL_SECS` 60, `REFRESH_HORIZON_SECS` 900, `REFRESH_BATCH` 100,
`EXPIRE_INTERVAL_SECS` 60, `DELIVER_INTERVAL_SECS` 5, `DELIVER_BATCH` 100,
and the proxy's rate limits per instance (token buckets: past the burst a
call is 429 with `Retry-After`; a rate of 0 turns one off):
`RATE_USER_BURST` 200, `RATE_USER_PER_SEC` 20, `RATE_CONNECTION_BURST` 100,
`RATE_CONNECTION_PER_SEC` 10.

## Migrating

`connector_service migrate` applies the database migrations to
`CONNECTOR_DATABASE_URL` and exits (nonzero on failure). It reads nothing
else (`ENVIRONMENT` at most), so the one-off task before a deploy needs no
KMS, secrets or token configuration. The boot migrates too; a no-op once
applied.

## Run it locally

```sh
services/connector_service/local/run.sh            # foreground; Ctrl-C stops the service
services/connector_service/local/run.sh --detach   # background; log in the state dir
services/connector_service/local/run.sh --down     # remove what it started
```

It starts Postgres 16 and LocalStack KMS (`local/compose.yaml`; an init hook
makes `alias/connector-local`) as the compose project
`connector-local-<instance>` on free ports, builds `connector_service` and
the `connector` CLI, runs `connector_service migrate`, then boots the service
with `ENVIRONMENT=local` and prints its URLs. The instance (`--instance`,
default this checkout's directory name) keeps its ports and state in
`~/.local/state/connector-local/<instance>/`, so a rerun reuses them;
`--down` removes only that instance's service, containers, volumes and
tailscale mapping. `--no-build` skips the build, `--traces off` the OTLP
export (on by default when a collector listens on `127.0.0.1:4317`, e.g.
the local stack's LGTM: Grafana on `:3001`, service `connector_service`).

The public origin is `http://localhost:<public port>` (overriding
`ConnectorPublicUrl` and friends), so the CIMD document and callback name
the port in use. The private API wants a connector token on every route but
`/health`; the script makes a local key pair once
(`~/.local/state/connector-local/token/`, `connector keygen`), sets
`CONNECTOR_TOKEN_PUBLIC_KEYS` to its public half and the issuer and audience
to Macro's local ones (`local`, `connector-service-local`), and prints a
`connector mint-token` command (a token lives at most 300 s; mint one per
use).

Secrets: `--secrets <file>` (default `secrets.example.json`). A plain JSON
file must be outside the repository. A SOPS-encrypted one (any file with a
top-level `sops` key) runs the service under `sops exec-file --no-fifo`, so
the plaintext only exists in sops' temporary file while the service runs;
the script never prints or copies it. `sops` comes from `nixpkgs#sops` when
it isn't on `PATH`; the age key is `SOPS_AGE_KEY_FILE`, defaulting to
`~/.config/connector-dev/age.key` for a file in that directory.

`secrets.example.json` holds obviously fake values in the documented shape:
an all-zero sealer key and a fake OAuth client
(`fake-<provider>-client-id`) for every definition the catalog check says
needs one. No definition needs a GitHub App key yet. When a definition is
added, a boot that stops at the check lists what's missing, one
`provider: where: problem` line each; add a fake entry for it.

The log shows `connector database migrated`, the local-secrets warning,
`provider catalog checked`, `scheduled job started` for `deliver_events`,
`refresh_due` and `expire_sessions`, and `connector service listening`. A
round that fails logs `scheduled round failed`; a good one logs nothing (it
is a span). Then, with the printed ports:

- `/health` on both ports: 200 `healthy`.
- `/providers` on the private port: 401 without a token, 200 with one.
- `/v1/oauth/client-metadata.json` on the public port: the shared Client ID
  Metadata Document. It answers only on the public origin's host. With
  `CONNECTOR_CIMD_PARTITIONS` set,
  `/v1/oauth/clients/{partition}/client-metadata.json` serves each
  partition's; any other partition is 404.

## Testing against real vendors through dev's callback forward

Vendors only send the browser back to callbacks registered with them:
`https://connect.dev.macro.com/v1/oauth/callback` (and
`https://connect-dev.macro.com/v1/oauth/callback` for slack and dialpad),
served by the old dev Macro Connect. That deployment forwards a callback
whose `state` is `fwd.<key>.<port>.<own state>` to `<base of key>:<port>/v1/oauth/callback`
with the query as the vendor sent it (keys: `localhost` is
`http://localhost`; each tailnet key is `https://<tailnet host>` of one
machine; macro-connect's `docs/runbooks/callback-forward.md`). A local run then
completes real flows:

```sh
services/connector_service/local/run.sh --forward localhost \
  --secrets ~/.config/connector-dev/secrets.dev.sops.json [--app-origin <url>]
# or, for a browser elsewhere on the tailnet:
CONNECTOR_FORWARD_BASE=https://<tailnet host> \
  services/connector_service/local/run.sh --forward <key> --secrets ...
```

- `--forward localhost`: the browser is on this machine; the forward's port
  is the public port, and the hosted page is `http://localhost:<public port>`.
- `--forward <key>` (a tailnet key) with `--forward-base` or
  `CONNECTOR_FORWARD_BASE` set to the origin dev maps `<key>` to: the public
  port goes on the tailnet over HTTPS with
  `tailscale serve --bg --https=<free port>`, which becomes the forward's
  port, and the hosted page is `<base>:<port>`. `--down` removes that
  mapping only.
- Either way the script sets `CONNECTOR_CALLBACK_FORWARD=<key>:<port>`, so
  every `state` starts `fwd.<key>.<port>.` (the session ID carries the
  prefix, so the callback reads its session from the whole `state` and
  compares the whole value with what it sent; a callback without the prefix
  names no session), and pretends to be dev's public host:
  `OVERRIDE_CONNECTOR_PUBLIC_URL=https://connect.dev.macro.com` and
  `OVERRIDE_CONNECTOR_LEGACY_PUBLIC_URL=https://connect-dev.macro.com`, so
  vendors get dev's registered callbacks (and MCP vendors dev's CIMD client
  ID, which they fetch from dev). `OVERRIDE_CONNECTOR_HOSTED_URL` is the
  origin the browser reaches; the boot logs a warning naming both origins.
- The secrets must hold dev's OAuth clients for the providers under test;
  the dev secrets above do.
- `--app-origin <url>` sets `OVERRIDE_APP_SERVICE_URL`, the only origin a
  finished flow may land on (`ConnectOptions::callback_url`), e.g. a local
  listener standing in for Macro's web app.

Expect: `POST /connect/{provider}` answers with the hosted page on this run;
it redirects to the vendor with
`redirect_uri=https://connect.dev.macro.com/v1/oauth/callback` and
`state=fwd.<key>.<port>.…`; after consent the vendor sends the browser to
dev, which 303s it here to `/v1/oauth/callback`, and the flow lands on the
app origin with `?session=` and a confirm code. A callback reaching dev
without the prefix (e.g. a marketplace install, which has no `state`) stays
there. Dev's own deployment works the same way: it is served on
`https://connector.dev.macro.com` (`ConnectorHostedUrl`) with
`CONNECTOR_CALLBACK_FORWARD=connectordev:443`, while its public origin stays
dev's registered host. Prod has no forward: `CONNECTOR_CALLBACK_FORWARD`,
any `devtest-` kid in `CONNECTOR_TOKEN_PUBLIC_KEYS`, and a hosted origin other
than the public one (`OVERRIDE_CONNECTOR_HOSTED_URL`) are refused there.

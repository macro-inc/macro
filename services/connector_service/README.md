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
`ConnectorEventsUrl` (a placeholder for Macro's events receiver, which isn't
built yet; see [AGENTS.md](AGENTS.md)). Override one with `OVERRIDE_<NAME>`
in the process environment.

| Variable | Required | Meaning |
| --- | --- | --- |
| `ENVIRONMENT` | no (prod) | `local`, `dev`, `prod` |
| `PORT` / `PUBLIC_PORT` | no (8080 / 18080) | private API / public pages; must differ |
| `CONNECTOR_DATABASE_URL` | yes | the connector's own Postgres (secret) |
| `CONNECTOR_KMS_KEY_ID` | yes | the vault's KMS key ID, ARN or alias |
| `CONNECTOR_SECRET_IDS` | hosted | JSON array of Secrets Manager IDs (`connector_outbound::secrets`) |
| `CONNECTOR_LOCAL_SECRETS_FILE` | local only | the same JSON from a file; refused unless `ENVIRONMENT=local`, never a fallback |
| `CONNECTOR_CIMD_PARTITIONS` | no | JSON array of 32-hex per-customer CIMD partitions |
| `CONNECTOR_SESSION_PREFIX` | no | what every session ID and OAuth `state` starts with (1–32 of `A-Z a-z 0-9 _ -`); for dev's state forward, below |
| `AUDIENCE`, `ISSUER`, `MACRO_API_TOKEN_ISSUER`, `JWT_SECRET_KEY`, `MACRO_API_TOKEN_PUBLIC_KEY` | yes | Macro token verification (`macro_auth`); locally the values, hosted the secret names |
| `LOCAL_AWS_URL` | local only | LocalStack (`macro_aws_config`); refused unless local |

Tuning, with defaults: `DATABASE_MAX_CONNECTIONS` 10,
`REFRESH_LOCK_MAX_CONNECTIONS` 20 (the lock's own pool: one per connection
refreshing at once), `SESSION_TTL_SECS` 600, `REFRESH_EARLY_SECS` 120, `REFRESH_INTERVAL_SECS` 60,
`REFRESH_HORIZON_SECS` 900, `REFRESH_BATCH` 100, `EXPIRE_INTERVAL_SECS` 60,
`DELIVER_INTERVAL_SECS` 5, `DELIVER_BATCH` 100.

## Run it locally

From the repository root. Pick free ports (`ss -ltn`); these are examples.

```sh
docker run -d --name connector-pg -e POSTGRES_PASSWORD=password \
  -p 127.0.0.1:55491:5432 postgres:14
docker run -d --name connector-localstack -e SERVICES=kms \
  -p 127.0.0.1:45660:4566 localstack/localstack:4
# once LocalStack answers (a few seconds):
docker exec connector-localstack sh -c 'awslocal kms create-alias \
  --alias-name alias/connector-local \
  --target-key-id "$(awslocal kms create-key --query KeyMetadata.KeyId --output text)"'

nix develop -c cargo build -p connector_service

export ENVIRONMENT=local RUST_LOG=info PORT=18081 PUBLIC_PORT=18080
export CONNECTOR_DATABASE_URL=postgres://postgres:password@127.0.0.1:55491/postgres
export LOCAL_AWS_URL=http://127.0.0.1:45660 CONNECTOR_KMS_KEY_ID=alias/connector-local
export CONNECTOR_LOCAL_SECRETS_FILE=services/connector_service/secrets.example.json
export AUDIENCE=fake-local-audience ISSUER=fake-local-issuer \
  MACRO_API_TOKEN_ISSUER=fake-local-api-token-issuer \
  JWT_SECRET_KEY=fake-local-jwt-secret MACRO_API_TOKEN_PUBLIC_KEY=fake-local-public-key
./target/debug/connector_service
```

`secrets.example.json` holds obviously fake values in the documented shape:
an all-zero sealer key, a fake webhook key, and a fake OAuth client
(`fake-<provider>-client-id`) for every definition the catalog check says
needs one. No definition needs a GitHub App key yet. When a definition is
added, a boot that stops at the check lists what's missing, one
`provider: where: problem` line each; add a fake entry for it.

The log shows `connector database migrated`, the local-secrets warning,
`provider catalog checked`, `scheduled job started` for `deliver_events`,
`refresh_due` and `expire_sessions`, and `connector service listening,
private_port: 18081, public_port: 18080`. A round that fails logs `scheduled
round failed`; a good one logs nothing (it is a span). Then:

- `curl -i localhost:18081/health` and `localhost:18080/health`: 200
  `healthy`.
- `curl -i localhost:18081/providers` (no token): 401.
- `curl -i localhost:18080/v1/oauth/client-metadata.json`: the shared Client
  ID Metadata Document. The route answers only on the configured public
  origin's host (`localhost:18080` locally), so with another `PUBLIC_PORT`
  send `-H 'Host: localhost:18080'`. With `CONNECTOR_CIMD_PARTITIONS` set,
  `/v1/oauth/clients/{partition}/client-metadata.json` serves each
  partition's; any other partition is 404.

Ctrl-C logs `shutdown signal received` and `connector service stopped`.
Remove the containers afterwards (`docker rm -f connector-pg
connector-localstack`).

## Testing against real vendors through dev's state forward

Vendors only send the browser back to callbacks registered with them:
`https://connect.dev.macro.com/v1/oauth/callback` (and
`https://connect-dev.macro.com/v1/oauth/callback` for slack and dialpad),
served by the old dev Macro Connect. That deployment forwards a callback
whose `state` starts with an agreed prefix to an allowlisted local or
tailnet URL, with the query intact. A local run then completes real flows:

- Pretend to be dev's public host, so vendors get dev's registered
  callbacks (and MCP vendors dev's CIMD client ID, which they fetch from
  dev):
  `OVERRIDE_CONNECTOR_PUBLIC_URL=https://connect.dev.macro.com` and
  `OVERRIDE_CONNECTOR_LEGACY_PUBLIC_URL=https://connect-dev.macro.com`.
- Link the hosted page to this run instead, at an origin the browser
  reaches `PUBLIC_PORT` on (e.g. a `tailscale serve` HTTPS URL):
  `OVERRIDE_CONNECTOR_HOSTED_URL=https://<machine>.<tailnet>.ts.net:<port>`.
  `POST /connect/...` then answers with `/connect/{session}` there; the
  callback, CIMD client ID and documents keep the public origins. The boot
  logs a warning naming both origins.
- `CONNECTOR_SESSION_PREFIX=<prefix>`: every session ID, and so every OAuth
  `state` (`{session}.{random}`), starts with it, so the forward recognises
  this run's callbacks; the session is still read back from the `state`.
- Provider secrets from a file, as in the local run above
  (`CONNECTOR_LOCAL_SECRETS_FILE`, `ENVIRONMENT=local` only): a copy of
  `secrets.example.json` with the dev OAuth clients of the providers under
  test in place of their fakes. Keep it outside the repository.
- If the web app calling `POST /connect/...` isn't on `AppServiceUrl`'s
  local origin, override that too (`OVERRIDE_APP_SERVICE_URL`).

The prefix and the forward's allowlist are set by Tod's deploy of the
forward on the old dev Connect; use the values it publishes, and put this
run's hosted origin on the allowlist. Expect: the hosted page opens on this
run, the vendor's consent page shows dev's app, the vendor sends the
browser to `connect.dev.macro.com`, which redirects it here to
`/v1/oauth/callback?code=...&state=<prefix>...`, and the flow lands on
Macro's callback with `?session=`. A callback that reaches the old Connect
without the prefix (e.g. a marketplace install, which has no `state`) stays
there. None of this is for a deployed environment: there the overrides and
the prefix are unset.

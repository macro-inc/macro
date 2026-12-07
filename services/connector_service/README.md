# connector_service: configuration and running locally

The binary's guide is [AGENTS.md](AGENTS.md).

## Configuration

Stable URLs are typed in `service_urls`, never env vars:
`ConnectorPublicUrl` (public origin; local `http://localhost:18080`, the
callback registered for local development), `ConnectorLegacyPublicUrl` (an
alias origin when it differs: dev's `connect-dev.macro.com`, holding the
callback for `slack`), `AppServiceUrl` (the only callback origin) and
`ConnectorEventsUrl` (Macro's events receiver, not built yet). Override one
with `OVERRIDE_<NAME>` in the process environment.

| Variable | Required | Meaning |
| --- | --- | --- |
| `ENVIRONMENT` | no (prod) | `local`, `dev`, `prod` |
| `PORT` / `PUBLIC_PORT` | no (8080 / 18080) | private API / public pages; must differ |
| `CONNECTOR_DATABASE_URL` | yes | the connector's own Postgres (secret) |
| `CONNECTOR_KMS_KEY_ID` | yes | the vault's KMS key ID, ARN or alias |
| `CONNECTOR_SECRET_IDS` | hosted | JSON array of Secrets Manager IDs (`connector_outbound::secrets`) |
| `CONNECTOR_LOCAL_SECRETS_FILE` | local only | the same JSON from a file; refused unless `ENVIRONMENT=local`, never a fallback |
| `CONNECTOR_CIMD_PARTITIONS` | no | JSON array of 32-hex per-customer CIMD partitions |
| `CONNECTOR_TEMPORARY_SKIP_CORE_CHECK` | no | see Gotchas; refused unless local |
| `AUDIENCE`, `ISSUER`, `MACRO_API_TOKEN_ISSUER`, `JWT_SECRET_KEY`, `MACRO_API_TOKEN_PUBLIC_KEY` | yes | Macro token verification (`macro_auth`); locally the values, hosted the secret names |
| `LOCAL_AWS_URL` | local only | LocalStack (`macro_aws_config`); refused unless local |

Tuning, with defaults: `DATABASE_MAX_CONNECTIONS` 10,
`REFRESH_LOCK_MAX_CONNECTIONS` 5 (the lock's own pool), `SESSION_TTL_SECS`
600, `REFRESH_EARLY_SECS` 120, `REFRESH_INTERVAL_SECS` 60,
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
export CONNECTOR_TEMPORARY_SKIP_CORE_CHECK=true   # while the core is a stub
./target/debug/connector_service
```

`secrets.example.json` holds obviously fake values in the documented shape
(an all-zero sealer key, a fake webhook key and one fake provider client).
The log shows `connector database migrated`, the local-secrets warning, the
`CONNECTOR_TEMPORARY_SKIP_CORE_CHECK` warning, `scheduled job started`
(`deliver_events`) and `connector service listening, private_port: 18081,
public_port: 18080`. `curl -i localhost:18081/health` (and `:18080`) answers
503 with the skip explained; without the flag it is 200 once the core lands.
Ctrl-C logs `shutdown signal received` and `connector service stopped`.
Remove the containers afterwards (`docker rm -f connector-pg
connector-localstack`).

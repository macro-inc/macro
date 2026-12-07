# connector_outbound

I/O adapters for the outbound ports (phase 1). Family guide: [`connector`](../AGENTS.md).

## Keys, secrets, tokens and system

- `AesSealer`, `KmsVault` (`macro_kms` envelope bound to the user's SHA-256
  and the connection), `AwsSecrets`/`LocalSecrets` (JSON in `src/secrets.rs`;
  local-only), `JwtMacroTokens`, `SystemClock`, `OsIds`.
- Never change the vault's context, sealed JSON or byte layouts: stored values
  stop opening. A KMS IAM denial makes every vault `open` `NeedsReauth`.

## Postgres and webhooks (`postgres`, `events`)

- The service's own database, not macrodb; schema in `migrations/`, applied
  by the binary with `postgres::MIGRATOR`. IDs come from code (core `Ids`,
  `macro_uuid`); never `uuidv7()` (prod may run Postgres 14). Times are Unix
  seconds (`bigint`).
- Runtime `sqlx::query*` with typed rows, not the checked macros: the
  workspace `.sqlx` cache is prepared against macrodb, which lacks these
  tables, and CS-09 bans a crate-local one. The contract suites run every query.
- At rest: credentials as the `Vault` sealed them; `FlowState` and DCR client
  secrets sealed with `seal::Sealer`, bound to the session ID / issuer and
  client ID. Spans carry connection and session IDs, never the `MacroUserId`.
- `PgRefreshLock` holds a session advisory lock on a pooled connection; give
  it its own pool. A dropped guard unlocks on a spawned task; an abandoned
  wait closes its connection.
- `Events::publish` writes `event_outbox`; `WebhookDelivery::deliver_due`
  (each scheduler round) POSTs due rows at least once, in order per
  connection, retrying with backoff (30 s doubling to 1 h, 15 attempts).
- Nothing purges yet: delivered outbox rows, finished sessions and audit rows
  need a retention job (no port for it).

## Webhook signature (for Macro's receiver)

`POST` body: the `model::Event` serde JSON. Headers: `connector-event-id`
(UUID, same on retries: dedupe on it), `connector-timestamp` (Unix seconds at
send), `connector-signature: v1=<hex>`, where hex is lowercase
HMAC-SHA256(secret, "{timestamp}.{body}") over the raw body bytes. Verify in
constant time and refuse stale timestamps. Any 2xx counts as delivered.

## Checks

- Tests need a Postgres 14+ (no pgvector), e.g. `docker run -d --name <x>
  -e POSTGRES_PASSWORD=password -p 127.0.0.1:<port>:5432 postgres:14 -c
  max_connections=300`. Then, in `nix develop` with `SQLX_OFFLINE` unset:
  `DATABASE_URL=postgres://postgres:password@127.0.0.1:<port>/postgres cargo
  test -p connector_outbound` (each test gets its own database).
- `-- --ignored` reruns the vault and secrets contracts on LocalStack (needs
  Docker and `localstack/localstack:4`; fails loudly without them).

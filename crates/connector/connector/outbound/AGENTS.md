# connector_outbound

I/O adapters for the outbound ports. Family guide: [`connector`](../AGENTS.md).
Each module's docs say what it promises; the webhook signing scheme Macro
verifies is in `src/events.rs`, the secret's JSON shape in `src/secrets.rs`.

## Keys, secrets, tokens and system

- `AesSealer`, `KmsVault` (`macro_kms` envelope bound to the user's SHA-256
  and the connection), `AwsSecrets`/`LocalSecrets` (local-only),
  `JwtMacroTokens`, `SystemClock`, `OsIds`.
- `OsIds::with_session_prefix` starts every session ID (and so every OAuth
  `state`) with a `SessionPrefix` (`[A-Za-z0-9_-]{1,32}`, never `.`, which
  ends the session in a `state`); for dev's state forward only.
- Never change the vault's context, sealed JSON or byte layouts: stored values
  stop opening. A KMS IAM denial makes every vault `open` `NeedsReauth`.

## Postgres and webhooks (`postgres`, `events`)

- The service's own database, not macrodb; schema in `migrations/`, applied
  by the binary with `postgres::MIGRATOR`. IDs come from code; never
  `uuidv7()` (prod may run Postgres 14). Times are Unix seconds (`bigint`).
- Runtime `sqlx::query*` with typed rows, not the checked macros: the
  workspace `.sqlx` cache is macrodb's and CS-09 bans a crate-local one.
- At rest: credentials as the `Vault` sealed them; `FlowState` and DCR client
  secrets sealed with `seal::Sealer`, bound to the session / issuer + client.
  Spans carry connection IDs and a session's `session_tag` (a hash prefix:
  a pending session ID is a bearer capability), never the `MacroUserId`.
- `PgRefreshLock` takes a per-connection lock in the process first, then a
  session advisory lock on a pooled connection, so an instance uses one pool
  connection per connection ID refreshing; give it its own pool with an
  acquire timeout no shorter than its wait.
- Nothing purges yet: delivered outbox rows, finished sessions and audit rows
  need a retention job (no port for it).

## Transport (`transport`)

- `ReqwestTransport` is the only way out to the internet; its rules are in
  `src/transport.rs`. The address policy is `egress_guard`'s: extend it there.
- The workspace hack turns reqwest's `gzip` on for every crate, so
  `client_builder` turns each decoder off; tests prove bytes pass through.
- HTTP/1.1 only: the workspace's reqwest has no `http2` feature.

## Checks

- Tests need a Postgres 14+ (no pgvector), e.g. `docker run -d --name <x>
  -e POSTGRES_PASSWORD=password -p 127.0.0.1:<port>:5432 postgres:14 -c
  max_connections=300`. Then, in `nix develop` with `SQLX_OFFLINE` unset:
  `DATABASE_URL=postgres://postgres:password@127.0.0.1:<port>/postgres cargo
  test -p connector_outbound` (each test gets its own database; the transport
  tests use a local TLS server with the dev CA in `infra/local/certs`).
- `-- --ignored` reruns the vault and secrets contracts on LocalStack (needs
  Docker and `localstack/localstack:4`; fails loudly without them).

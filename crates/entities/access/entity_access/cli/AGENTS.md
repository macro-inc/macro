# entity_access_cli

Operator CLI for explaining why a user has (or lacks) access to an entity.
Family guide: [`entity_access`](../AGENTS.md).

## Usage

- Require `--env <local|dev|prod>`, `--user <macro|email>`, `--entity-id <id>`,
  and `--entity-type <kind>` (`thread` aliases `email_thread`).
- `--env local` reads `DATABASE_URL` and refuses any non-loopback host,
  connection-redirecting query parameters, uppercase `PG*`, and
  `LOG_SENSITIVE_BODIES`.
- `--env dev` and `--env prod` read the account-scoped Secrets Manager secret
  (`macro-db-dev` / `macro-db-prod`), validate the primary RDS hostname, enforce
  `verify-full` TLS against the pinned `us-east-1` RDS CA bundle, and refuse
  ambient `DATABASE_URL`, uppercase `PG*`, `LOCAL_AWS_URL`,
  `AWS_ENDPOINT_URL*`, and `LOG_SENSITIVE_BODIES`.
- Connections always set `default_transaction_read_only=on`.
- Result data (`--format text|json`, or `--json` shorthand) goes only to stdout.
  Diagnostics and tracing go strictly to stderr, filtered to `explain_access`
  targets so dependency logs cannot emit credentials.
- Exit codes: 0 success/help, 1 operational failure, 2 invalid arguments,
  3 guard refusal (ambient override or mismatched target).

```sh
cargo run -p entity_access_cli --bin explain_access -- \
  --env local --user 'macro|alice@example.com' --entity-type document --entity-id <id>
```

## Boundaries

Keep domain logic in `entity_access_core` and Postgres queries in
`entity_access_outbound`.

## Checks

- `SQLX_OFFLINE=true cargo test --locked -p entity_access_cli`
- `SQLX_OFFLINE=true cargo clippy --locked -p entity_access_cli --all-targets -- -D warnings`

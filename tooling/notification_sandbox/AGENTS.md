# notification_sandbox

## What it is

Local-only interactive CLI sandbox for exercising notification ingress, mobile push, SNS failure reconciliation, and email digest flows against local Postgres and Redis.

## Scope

- Owns: interactive sandbox CLI (`inbound`), pure local-target/ARN validation and payload builders (`core`), and local DB/Redis/AWS sandbox adapters (`outbound`).
- Not here: production notification domain or outbound adapters → `crates/notifications/notification/`.

## Gotchas

- Strictly local-only: never add a `--env` dev/prod selector. Postgres and Redis URLs are restricted to loopback hosts (`localhost`, `127.0.0.0/8`, `[::1]`) using `PgConnectOptions::new_without_pgpass` and `redis::ConnectionInfo`, and ambient `PG*` or `LOG_SENSITIVE_BODIES` variables are refused with exit code `3`.
- Real AWS SNS mode (`--sns-mode real`) validates `arn:aws:sns:...` endpoint ARNs and requires interactive confirmation on stderr or `--yes`, failing closed with exit code `3` on refusal, EOF, or non-TTY.
- Environment inputs (`DATABASE_URL`, `REDIS_URI`, `URL_SIGNING_HMAC`) are read once during composition via `macro_env_var::maybe_env_vars!` and must never be echoed in output, prompts, or errors.
- Tracing writes to stderr and filters strictly to `notification_sandbox` targets so dependency logs cannot leak credentials under `RUST_LOG=trace`.
- Exit codes: `0` success/quit/Ctrl-C, `1` operational failure, `2` clap usage error, `3` target/confirmation refusal.

## Checks

- `SQLX_OFFLINE=true cargo test --locked -p notification_sandbox` (100% offline unit + subprocess tests).
- `SQLX_OFFLINE=true cargo clippy --locked -p notification_sandbox --all-targets -- -D warnings -Dclippy::disallowed_methods`.

## Related

- Skills: `pattern-cli` · Docs: `docs/development/cli.md`

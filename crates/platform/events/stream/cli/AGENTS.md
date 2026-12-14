# stream_cli

Command-line entry points that compose the stream family layers. Family guide: [`stream`](../AGENTS.md).

## `stream_stdin`

`stream_stdin` is a strictly local-only tool that pipes non-empty stdin lines onto a local Redis + PostgreSQL stream.

- Connection URLs are resolved in order: `--redis-url` → `REDIS_URL` → `DBURL` → `redis://127.0.0.1:6379`, and `--database-url` → `DATABASE_URL` → `postgres://localhost/macrodb`.
- Both URLs are strictly restricted to loopback hosts (`localhost`, `127.0.0.0/8`, `[::1]`) with explicit connection builders (`PgConnectOptions::new_without_pgpass` and `redis::ConnectionInfo`) and no ambient `PG*` or `LOG_SENSITIVE_BODIES` overrides.
- Stream targeting defaults to `--entity-type channel`, `--entity-id 019467c2-49d0-7d99-b0b9-d535811a337d`, and `--stream-id stdin`.
- Destructive stream cleanup is opt-in via `--cleanup --yes` (stdin carries stream lines, so `--cleanup` without `--yes` refuses before connecting).
- Results go to stdout (plain text or one JSON document with `--json`); diagnostics and refusals go to stderr.
- Exit codes: `0` success or help, `1` operational failure, `2` invalid arguments, `3` refused target or override.

## Boundaries

Keep domain behavior in `stream_core`, stream storage in `stream_outbound`, and CLI grammar/target checks inside `src/bin/<name>/{main,inbound,core,outbound}.rs`.

## Checks

- `just rust-check -p stream_cli --all-targets`
- `just rust-test -p stream_cli` (unit and subprocess tests use local fakes and fail-closed refusals).

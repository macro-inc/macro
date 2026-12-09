# seed_cli

## What it is

Local development and E2E seeding CLI, plus a separate `@macro-test.com` Gmail fixture runtime.

## Start here

- `src/main.rs`: thin composition root dispatching offline/Gmail vs local-stack commands and mapping `Outcome` to `ExitCode` (0 success, 1 failure, 2 clap usage, 3 refused).
- `src/inbound.rs`: root clap `Cli` (`--yes`), boundary ID/email parsers, interactive stderr confirmation, and exit status mapping.
- `src/core/target.rs`: unified local-URL and environment guardrails (`DATABASE_URL`, `FUSIONAUTH_BASE_URL`, `LOCAL_AWS_URL`, optional sync/lexical URLs, `ENVIRONMENT`, scenario opt-ins, and Gmail test-account/webhook checks).
- `src/outbound/telemetry.rs`: stderr-only tracing subscriber.
- `src/service/db.rs`: seeding operations and the mockable database boundary.
- `src/service/db/sql_types.rs`: private PostgreSQL access-level codec. Public scenario arguments keep the neutral `AccessLevel` from `permissions_types::share_permission::access_level`.

## Boundaries

- Every stack-connected command must validate local targets through `core::target::resolve_stack_target` before connecting; never expand supported environments beyond local stacks (and `@macro-test.com` for `gmail`).
- Require interactive stderr confirmation or `--yes` before any database/service/mailbox mutation, including `scenario apply --force` schema resets; fail closed on non-TTY/EOF/refusal with exit code 3.
- Keep command results on stdout and route tracing, prompts, progress warnings, and errors to stderr.
- Keep scenario choices in commands and convert neutral permission values at the database bind. Do not expose private SQL representations in mock APIs.

## Checks

- `SQLX_OFFLINE=true cargo test -p seed_cli` for offline parser, guardrail, confirmation, and mock-service unit tests.
- `cargo test -p seed_cli` with `SQLX_OFFLINE` unset and local MacroDB available for live SQL verification.

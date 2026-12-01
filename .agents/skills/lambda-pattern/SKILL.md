---
name: lambda-pattern
description: How AWS Lambda handlers are built here in Rust — lambda_runtime binaries in services/*_handler, MacroEntrypoint telemetry flushed per invocation, one-connection Postgres pools, a thin handler over a domain service, and the Pulumi Lambda component. Load before adding or changing a Lambda, an SQS/SNS/EventBridge-triggered handler, or its stack.
---

# Lambda pattern

Lambdas are small Rust binaries under `services/` (`*_handler`, `*_trigger`,
`*_poller`) driven by `lambda_runtime`. Use one for a short, event-triggered
step (an SNS bounce, a scheduled sweep, an S3 upload); use an ECS worker for
anything long-running, stateful, or needing a drain
([background-jobs-pattern](../background-jobs-pattern/SKILL.md)).

## Copy from

`services/notification_retention_handler` is the current model:

- `src/main.rs`: `let telemetry = Arc::new(MacroEntrypoint::default().init());`
  kept for the process; after each invocation's handler returns (its root span
  closed), `telemetry.force_flush()` under a timeout. A flush failure is logged
  and never changes the operation's result, so it can't turn a committed write
  into a retry. Never `shutdown()` a warm provider.
- One-connection pool built from `PgConnectOptions` with `application_name`,
  `statement_timeout`, `lock_timeout`, and `idle_in_transaction_session_timeout`,
  plus an `acquire_timeout`.
- `src/handler.rs`: decode the event, call one domain service, map the result.
  Policy lives in the owning domain crate (here `notification::domain::retention`).
- Infra: `infra/stacks/notification-service/retention.ts` with the `Lambda`
  component from `infra/packages/lambda` (reserved concurrency, schedule, scoped
  secret access, Datadog extension).

`services/email_suppression_handler` shows the same split inside one service
crate (`domain/`, `outbound/`, `composition.rs`, `handler.rs`).

## How we do it

- Config arrives as environment variables from the stack's `envVars`, read with
  `env_vars!`; no `.context()` on them (CS-16), and binaries return typed
  errors, not `anyhow` (CS-46/56). Most older handlers predate both; don't copy
  them.
- Each invocation is idempotent: SQS and SNS deliver at least once, and a
  timeout retries the whole event.
- A destructive handler defaults to a dry run unless the event says otherwise
  (`{"dry_run":false}` in the retention handler).
- Build with the service's `just services/<name>/build` (`cargo lambda build
  --release --output-format zip`, offline SQLx) or `just build_lambdas`.

## Gotchas

- `lambda_runtime::run` keeps the process warm between invocations: anything
  built in `main` (pool, clients, telemetry) is reused, anything per-request
  must not leak into it.
- Spans that are still open at flush time are lost; flush only after the
  handler's future completes.
- Unit tests cannot prove the deployed extension exported traces; verify a
  dry run in Datadog after an approved deploy. Agents never deploy.

## Test

Test the domain service with fakes, and the handler with literal event JSON
(SNS/SQS/EventBridge payloads) decoded through the real types: `cargo test -p
<handler>` with `SQLX_OFFLINE` unset. Infra has its own tests
(`bun test stacks/<stack>/<file>.test.ts` from `infra/`).

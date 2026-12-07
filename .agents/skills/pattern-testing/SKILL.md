---
name: pattern-testing
description: "How tests are written and run here — Rust domain tests with hand-written port fakes, #[sqlx::test] database tests with SQL fixtures, wiremock and provider emulators, insta snapshots, paused time, the local and email end-to-end suites, and web vitest. Load before writing or fixing a test, choosing what kind of test a change needs, or when a test is flaky."
---

# Testing pattern

What to test, and when not to, is in [CODING.md](../../../CODING.md) (Tests):
behaviour not names, explicit literals, no tiny helpers, no sleeps or polling, a
regression test only where the bug could plausibly return.

## Role model

`crates/accounts/user_api_key`: `core/src/service/test.rs` drives the service
through hand-written port fakes with explicit literals, and the repository is
covered by `#[sqlx::test]` against the real schema.

Don't copy: `mockall` expectations for whole services, `sleep` or polling in
tests.

## Rust: pick the layer

| Testing | Tool | Copy |
| --- | --- | --- |
| Domain service policy and orchestration | Hand-written fakes implementing the ports; `mockall` only for a narrow interaction assertion (CS-65) | `crates/accounts/user_api_key/core/src/service/test.rs` |
| Repository SQL | `#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS", fixtures("…"))]` (`macro_db_migrator`), fresh database per test, SQL fixtures beside the test | `crates/testing/backend_integration_tests/tests/access_requests/workflow.rs` + `tests/fixtures/` |
| Outbound HTTP client | `wiremock` | any `*_client` crate's tests |
| A provider (Gmail, Calendar, Outlook, a model, Capsolver) | The emulator crates: `gmail_emulator`, `outlook_emulator`, `model_emulator`, `capsolver_emulator`, typed URLs overridden per [pattern-config](../pattern-config/SKILL.md) | `cargo test -p gmail_emulator calendar` |
| Transcripts, replays, large outputs | `insta` snapshots | `crates/ai/cloud_agents/codex_cloud_agents/cli/tests/fold.rs` |
| Wire contracts (Kafka, SQS, HTTP bodies) | Assert a full JSON literal | `crates/comms/messages/outbound/src/broker/test.rs` |
| Time, timers, retries | `#[tokio::test(start_paused = true)]`; signal with `oneshot`/`Notify`/`watch`, never `sleep` or `yield_now` (CS-66) | |
| HTTP handler mapping | Router with fake services, `tower::ServiceExt::oneshot` | `crates/accounts/account_manager/inbound/src/axum_router/test.rs` |
| Several services together | `crates/testing/local_e2e` via `just local-e2e-rust` (isolated named stack); `crates/testing/email_e2e` via `just email-e2e` | their `AGENTS.md` |

Tests live in a sibling `test.rs` (`src/foo.rs` → `src/foo/test.rs`, CS-49);
integration tests in the crate's `tests/`.

## Run

```bash
unset SQLX_OFFLINE
cargo test -p <package>          # the name from Cargo.toml
```

Database tests need local Postgres (`just run_dbs -d && just setup_test_envs &&
just setup_macrodb`) and compile against the live schema, not `.sqlx`. CI
pre-migrates `template1` so each `#[sqlx::test]` database starts migrated; a test
that builds its own schema resets `public` first
([database guide](../../../docs/development/database.md#pre-migrated-test-template)).
There is no root `just test`.

## Web

`bun run test` in `apps/web` (vitest). Component and query tests follow
`apps/web/docs/testing-best-practices.md` (Solid testing library, a fresh
`QueryClient` per test) and `apps/web/docs/graphql-cache-testing.md` for the
normalized cache. Mutation documents need a cache policy or
`mutation-coverage.test.ts` fails. Browser checks follow
[the app agent guide](../../../docs/agent-guide/README.md) and the
`browser-verifier` subagent.

## Gotchas

- Never set `SQLX_OFFLINE=true` for tests; it hides schema drift.
- Keep test threads low on a small machine; parallel migrations can exhaust
  `/dev/shm` or locks (see the database guide).
- End-to-end suites mutate their own isolated stack; never point them at
  shared dev data.
- An authorization change updates allow and deny regression tests.
- A flaky test is a bug in the test or the code: find the race and fix it with
  a real synchronization primitive, don't retry it.

# email_e2e

## What it is

The end-to-end suite for Email and Calendar. Real `email_service` and
`pubsub_workers` (plus, when a scenario asks, `calendar_service`,
`document_storage_service`, the search indexer and `email_focus_worker`) run as
processes against `gmail_emulator` and `outlook_emulator`, each scenario with
its own Postgres database, Redis database and SQS queues. `src/` is the
harness; `tests/` holds the scenarios.

## Start here

- `tests/gmail.rs`, `tests/outlook.rs`: one worked scenario per provider.
- `tests/journey_*.rs`: whole user journeys, per provider.
- `src/stack.rs`: `Stack` and `StackOptions`, what a scenario can start.
- `src/inbox.rs`, `src/user.rs`: the scenario's vocabulary.
- `src/evidence.rs`: the per-scenario record coverage is computed from.
- `coverage/functions.toml`: each email function and the entry points it uses.

## Scope

- Owns: the harness, the scenarios, and the coverage data in `coverage/`.
- Not here: the Google and Microsoft fakes → `crates/gmail_emulator`,
  `crates/outlook_emulator`; one crate's logic → that crate's tests.
- The browser suite lives in `apps/web/tests/email-e2e`; `src/stack_server.rs`
  (bin `email_e2e_stacks`) serves it stacks. Add a route there for a new lever.

## Recipes

- New route, resolver, message type or provider method: in the same change, a
  scenario that reaches it or a reasoned entry in `coverage/waivers.toml`;
  regenerate `coverage/entrypoints.tsv` with `cargo x email-coverage list`.
- New function: a scenario, a `coverage/checks.tsv` row, and a
  `coverage/proofs.tsv` row added only after watching the scenario fail with
  the break in and pass with it out.
- Known bug fixed: its scenario passes and coverage fails; drop the `#[ignore]`
  and the function's `bug` in `coverage/functions.toml`, then add checks and proofs.

## Checks

- `just email-e2e [filter]` in `nix develop`, with `EMAIL_E2E_SQS_URL` (an
  ElasticMQ: `docker run -p 9324:9324 softwaremill/elasticmq-native:1.7.1`),
  `EMAIL_E2E_KAFKA_BROKERS`, and Postgres/Redis from `DATABASE_URL`/`REDIS_URI`.
  It builds the services; document storage needs `bun install` or
  `CODE_MODE_ASSETS_DIR`.
- Search scenarios also need `EMAIL_E2E_OPENSEARCH_URL` (ICU plugin, indices
  from `infra/stacks/opensearch/helpers/scripts/create_indices.ts`).
- New or changed scenario: `just email-e2e --stress-count 20 <name>`.
- Coverage: `just email-e2e-coverage --enforce` after a run, as CI does.
- Changed `src/stack_server.rs`: `just email-e2e-browser`.
- Not in PR CI: it runs on `main` pushes and nightly. Manual runs and alerts:
  [CI guide](../../docs/development/ci.md#email-end-to-end-suites).

## Gotchas

- The default nextest profile skips this package; a bare `cargo test -p
  email_e2e` needs the servers and built binaries (`EMAIL_E2E_BIN_DIR`).
- Search and Focus scenarios each share one consumer group: keep them in
  `tests/search.rs` and `tests/focus.rs`, serial in `.config/nextest.toml`.
  CI has an OpenSearch only for `tests/search.rs`.
- Kafka topics and document storage's consumer groups are shared by every
  scenario: never assert on what document storage does with Kafka events.
- Provider retries keep production timing (60 s SQS visibility, Outlook
  `Retry-After`): give faults a short `Retry-After`.
- Only add to the harness's public surface; scenarios use what exists.
- Link inboxes through `in_progress_user_link` and `POST /email/init`, not OAuth.
- Evidence keeps shapes, never content: add a key to `KIND_KEYS` only if every
  value is a kind name, never user text, and cover it in `src/evidence/test.rs`.
- Bind listeners with `host::local_listener` and ports with `host::free_port`,
  releasing a `ReservedPort` only when the service starts, or parallel stacks
  run out of ports.
- A failing scenario prints its log directory under `target/debug/email-e2e/`.

## Related

- Docs: [browser suite](../../apps/web/tests/email-e2e/README.md),
  `crates/gmail_emulator/AGENTS.md`, `crates/outlook_emulator/AGENTS.md`,
  `services/email_service/AGENTS.md`

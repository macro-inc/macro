# GraphQL cache tests

Read when changing the GraphQL normalized cache, its Solid live queries, its worker, or a mutation's cache behavior, and you need to know which test guards it and how to run it.

## How the cache is tested

Model-based property tests run generated operations against the real cache and a simpler reference model, and compare every observable state (optimistic flashes, stale subscribers, notifications for unrelated fields), not only the settled value.

- **DO** build the expected result from plain document lists and pending edits, never from the cache's own normalization or reads; the shared Rust oracle in `cache_core/tests/support/optimistic_model.rs` works this way.
- **DO** check both the immutable result and the live reactive objects in frontend tests, under Solid's browser build: one can be right while the other is stale.
- **DO** keep named regression tests and structural-cost tests beside the generated ones.
- **DO** turn each minimized counterexample into a named test.

## Which test guards what

Add a case to the test that owns the invariant.
Rust paths are under `crates/local_cache/`; web paths are under `apps/web/src/`.

| Boundary | Test | Invariant |
| --- | --- | --- |
| Rust engine | `cache_core/tests/model_fuzz.rs` | Every visible result equals committed data plus pending edits in order; a rejection removes only its edit; queue order survives restart. |
| Turso filesystem | `cache_turso/tests/model_fuzz.rs` | Eviction, queue order, optimistic rebase, and restart agree with the model on real database files. |
| Transaction failures | `cache_turso/src/storage/test/optimistic_atomicity.rs` | A failed write at any checkpoint changes no durable or visible state; a retry after reopen succeeds. |
| Mail membership | `soup_filter_cache_adapter/src/mail/test/reconciliation.rs`, `lib/graphql-cache/worker/browser-test/mail-reconciliation.browser.e2e.ts` | Contradicted facts stop matching without deleting threads; backfill gaps aren't negative evidence, nor is a gap queued writes explain (a pending mark-read doesn't keep a row the page left out; a pending Undo of an archive does). |
| Solid live queries | `lib/graphql-cache/exchange/live-query.fuzz.test.ts` | Subscribers converge, retained rows keep identity, single-field edits notify only that field. |
| Async query reader | `lib/graphql-cache/exchange/document-query-reader.test.ts` | An older reply never publishes over an accepted newer revision; invalidated reads can't resurrect a view. |
| Response shape | `lib/graphql-cache/exchange/live-query.test.ts` | Retained proxies keep entity identity; conflicting patches reject atomically; 1,000-row notification-cost tests. |
| Exchange and Solid adapter | `lib/graphql-cache/exchange/normalized-cache-exchange.test.ts` | A successful response retries local settlement without another request; old storage generations can't settle new transactions. |
| Mutation coverage | `lib/queries/mutation-coverage.test.ts` | Every mutation document declares optimism or an authoritative or inactive policy; resolver declarations can't drift from registration. |
| Project adapters, mentions | `features/projects/projects.test.tsx`, `lib/queries/agent-session/mentions.test.tsx` | Stable lookups don't vanish as siblings mount; disabled or denied identities stay hidden. |
| Rename, initiative transport | `features/entity/queries/rename.test.tsx`, `lib/service-clients/service-storage/initiative.test.ts` | Failed optimistic names don't linger; queued responses are acknowledgements; domain error codes survive settlement. |
| Project creation, task assignment | `features/projects/queries/create-project.test.ts`, `features/projects/queries/project-sources.test.ts` | Old operations can't publish into a replacement cache; per-task failures are kept. |
| Coordinator catch-up | `lib/graphql-cache/worker/coordinator-cache-changes.test.ts`, `lib/graphql-cache/worker/browser-test/parking.browser.e2e.ts` | One broad refresh per drained batch with all writes kept; old revisions never cross epochs. |
| Mail render transitions | `lib/queries/soup/graphql/browser-test/mail-flicker.browser.e2e.ts` | Repaired revisits show exactly the server ids at every row change, not only at the end. |
| Refresh ordering | `lib/queries/trailing-refetch.test.ts` | A change during a pending read gets a trailing read; disposed owners stop. |
| Cache handover | `lib/graphql-cache/checker/*.checker.test.ts` | No page loses its cache or a queued write; one engine holds the database; every request settles. |

## Run

Run Rust from the repo root and Vitest from `apps/web`.

```sh
nix develop --command env -u SQLX_OFFLINE cargo test -p cache-core
nix develop --command env -u SQLX_OFFLINE cargo test -p cache-turso
nix develop --command bunx vitest run src/lib/graphql-cache src/lib/urql-solid src/lib/queries/properties \
  src/lib/queries/soup/graphql/create-predicate-query.test.ts src/lib/queries/soup/create-keyed-projection.test.ts
```

Larger reproducible runs:

```sh
nix develop --command env -u SQLX_OFFLINE PROPTEST_CASES=2048 PROPTEST_RNG_SEED=20261004 cargo test -p cache-core --test model_fuzz
nix develop --command env -u SQLX_OFFLINE PROPTEST_CASES=256 PROPTEST_RNG_SEED=20261004 cargo test -p cache-turso --test model_fuzz
nix develop --command env CACHE_FUZZ_RUNS=2000 CACHE_FUZZ_SEED=20261004 bunx vitest run src/lib/graphql-cache/exchange/live-query.fuzz.test.ts src/lib/graphql-cache/exchange/live-query.test.ts src/lib/graphql-cache/exchange/document-query-reader.test.ts
```

- Defaults are 256 proptest cases and 250 fast-check runs.
- **DO** commit `model_fuzz.proptest-regressions`; proptest persists failing seeds there.
- **DO** replay a fast-check failure with `CACHE_FUZZ_SEED=<seed>` and the original `CACHE_FUZZ_RUNS`; the Solid model also takes `CACHE_FUZZ_PATH=<path>`.

## What the tests don't prove

- Generation covers supported schema shapes, not arbitrary GraphQL documents.
- Fault tests cover the adapter's transaction checkpoints, not power loss at every I/O; an uncertain commit retires the adapter until recovery.
- The Solid property test starts at the query-patch boundary, not across the worker and WASM transport.
- Entity reuse needs a selected `id` and a concrete `__typename`; without them snapshots replace entities, and aliases named `constructor`, `prototype`, or `__proto__` fall back to whole-result replacement.
- A storage reset reported with `queue: reset` discards a retained server response; late replies from the old generation are fenced.
- Settlement retry is not exactly-once network execution: non-idempotent server mutations need idempotency keys or reconciliation.
- Filter membership and order need a supported query plan or membership recipe; the property tests don't prove that arbitrary server filters can be kept locally.
- Full coverage also needs cross-tab browser checks of optimistic edits and rollback with delayed responses, storage-failure and worker-takeover tests against the real adapters, and longer rotating-seed runs.

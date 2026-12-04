---
pr: 12110
title: "fix(graphql-cache): keep queued writes across a recovery wipe"
date: 2026-11-25
area: "graphql-cache"
crates:
  - "cache-core"
  - "cache-turso"
  - "cache-wasm"
  - "client"
  - "turso-opfs"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-cache-testing.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/entity/queries/rename.ts"
  - "apps/web/src/features/projects/queries/create-project.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.test.ts"
  - "apps/web/src/lib/graphql-cache/checker/README.md"
  - "apps/web/src/lib/graphql-cache/checker/fake-engine.ts"
  - "apps/web/src/lib/graphql-cache/checker/handover-plants.checker.test.ts"
  - "apps/web/src/lib/graphql-cache/checker/known-violations.ts"
  - "apps/web/src/lib/graphql-cache/checker/properties.ts"
  - "apps/web/src/lib/graphql-cache/checker/scenarios.ts"
  - "apps/web/src/lib/graphql-cache/checker/sim.ts"
  - "apps/web/src/lib/graphql-cache/checker/world.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/graphql-cache/exchange/replacement-read.test.ts"
  - "apps/web/src/lib/graphql-cache/host/retirable-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.ts"
  - "apps/web/src/lib/graphql-cache/host/types.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-authority.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.integration.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/telemetry-otel.test.ts"
  - "apps/web/src/lib/graphql-cache/telemetry-otel.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.test.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/cache-lifecycle-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/cache-lifecycle.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/cache-recovery-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/fake-cache.engine-worker.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/playwright.config.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/playwright.production.config.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/queue-salvage-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/queue-salvage.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/queue-salvage.engine-worker.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/queue-salvage.html"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/vite.config.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-cache-changes.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-parking.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-visibility.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/stale-databases.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/stale-databases.ts"
  - "apps/web/src/lib/graphql-cache/worker/wasm-module.ts"
  - "apps/web/src/lib/graphql-cache/worker/worker-core.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/worker-core.ts"
  - "apps/web/src/lib/queries/channel/directory.test.tsx"
  - "apps/web/src/lib/queries/database-sql/local-routing.test.ts"
  - "apps/web/src/lib/queries/email/read-state.ts"
  - "apps/web/src/lib/queries/properties/graphql/mutation-settlements.test.ts"
  - "apps/web/src/lib/queries/properties/graphql/mutation-settlements.ts"
  - "apps/web/src/lib/queries/soup/backfill.test.tsx"
  - "apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-predicate-query.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-channel-list-updates.test.ts"
  - "crates/client/cache-core/src/codec.rs"
  - "crates/client/cache-core/src/engine.rs"
  - "crates/client/cache-core/src/engine/authority.rs"
  - "crates/client/cache-core/src/engine/authority/test.rs"
  - "crates/client/cache-core/src/engine/retirement.rs"
  - "crates/client/cache-core/src/identity.rs"
  - "crates/client/cache-turso/AGENTS.md"
  - "crates/client/cache-turso/src/lib.rs"
  - "crates/client/cache-turso/src/storage.rs"
  - "crates/client/cache-turso/src/storage/queue_salvage.rs"
  - "crates/client/cache-turso/src/storage/queue_salvage/file.rs"
  - "crates/client/cache-turso/src/storage/queue_salvage/read.rs"
  - "crates/client/cache-turso/src/storage/queue_salvage/test.rs"
  - "crates/client/cache-turso/tests/draft_identity.rs"
  - "crates/client/cache-wasm/AGENTS.md"
  - "crates/client/cache-wasm/src/query_telemetry.rs"
  - "crates/client/cache-wasm/src/shell.rs"
  - "crates/client/cache-wasm/src/shell/salvage.rs"
  - "crates/client/cache-wasm/src/shell/test.rs"
  - "crates/client/cache-wasm/src/shell/test/queue_salvage.rs"
  - "crates/client/turso-opfs/AGENTS.md"
  - "crates/client/turso-opfs/README.md"
  - "crates/client/turso-opfs/src/browser.rs"
  - "crates/client/turso-opfs/src/browser/sidecar.rs"
  - "crates/client/turso-opfs/src/browser/test.rs"
  - "crates/client/turso-opfs/src/browser/test/sidecar.rs"
  - "crates/client/turso-opfs/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(graphql-cache): keep queued writes across a recovery wipe

[#12110](https://github.com/macro-inc/macro/pull/12110), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

When an engine dies in a live page, the next open wipes the database, because nobody can tell what a killed writer left behind. The mutation queue is in that database. Writes the cache had accepted, and may never have sent, were gone with it, and pages were told nothing about them. Production opens this way about a hundred times a week.

## Fix

A recovery wipe now copies the queue out of the old database first and puts it into the new one under the same IDs.

```
 lock ─ read side file ─ read queue from the old database ─ append it to <scope>-salvage, flush
      ─ wipe ─ open ─ one transaction: import the queue + marker ─ remove the side file
```

Killed before the append is durable: the old database still has the queue. Killed after it: the side file has it, with a checksum, and the next open imports it. Killed after the import: the marker says this queue is already held. Reading is tried three times and importing three times, then the cache goes on without the queue and says so, so no damaged file can hold the cache off.

Every page learns `preserved` or `reset` with the handshake; `reset` is what any recovery wipe reported so far. A host that is told `reset` ends the waits of its own accepted writes as it did before.

| Crosses | Stays behind |
| --- | --- |
| `mutation_queue` rows: ID, operation, lease, attempts, account, creation time | `records` nothing queued refers to: they are fetched again |
| `optimistic_layers` of those rows | Exact, search and index tables: rebuilt |
| `optimistic_index_documents` with their exact, integer and sort facts and their uncertainty | `meta` of the database itself: storage generation, namespace |
| `mutation_retry` counts | |
| `records` rows that alias a local key the queue uses | |
| Account and access-policy `meta` (`__meta:identity`, authority) | |
| The queue's `sqlite_sequence` position, so an ID is never given out twice | |

| Commit | Change |
| --- | --- |
| `name the metadata a database's queue depends on` | No behavior change. |
| `keep a side file that a database wipe leaves alone` | `Sidecar` in `turso-opfs`. |
| `copy the mutation queue from one database into the next` | Reading, framing and importing in `cache-turso`. |
| `keep queued writes across a recovery wipe` | `cache-wasm` uses it on the recovery open. |
| `remember that an import lost a queue's ids` | A queue renumbered once is never called whole later. |
| `tell pages whether a wipe kept the mutation queue` | `queue` in the engine and page handshakes, hosts and telemetry (`queueOutcome`, `queueKept`, `queueDropped`). |
| `check that a wipe keeps the queue in every explored schedule` | The checker's wipe entries become violations. |
| `build the browser harness again` | The harness had lost its JSX plugin and one export. |
| `kill engines anywhere in a recovery wipe` | The kill fuzz. |
| `know a wiped-for database that has no generation` | A queue copied from a database that never wrote a generation was imported twice. |
| `never call a queue whole that followed an unread one` | an older copy imported after an unread database reported `preserved`. |
| `end a queue's copy with the account it belongs to` | a leftover side file survived a logout and could be imported for the next account. `clear()` and logout wipes remove it and fail when they cannot. |
| `carry a queue only u

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/12110)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/queries/create-project.test.ts`
- `apps/web/src/lib/core/context/quickAccess/projected-list.test.ts`
- `apps/web/src/lib/graphql-cache/checker/handover-plants.checker.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/replacement-read.test.ts`
- `apps/web/src/lib/graphql-cache/host/retirable-host.test.ts`
- `apps/web/src/lib/graphql-cache/host/tauri-host.test.ts`
- `apps/web/src/lib/graphql-cache/host/worker-authority.test.ts`
- `apps/web/src/lib/graphql-cache/host/worker-host.integration.test.ts`
- `apps/web/src/lib/graphql-cache/host/worker-host.test.ts`
- `apps/web/src/lib/graphql-cache/telemetry-otel.test.ts`
- `apps/web/src/lib/graphql-cache/telemetry.test.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/cache-lifecycle-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/cache-lifecycle.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/cache-recovery-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/fake-cache.engine-worker.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/playwright.config.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/playwright.production.config.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/queue-salvage-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/queue-salvage.browser.e2e.ts`

## Prior art

_not recorded_

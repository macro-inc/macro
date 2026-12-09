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
source: enriched
---

# fix(graphql-cache): keep queued writes across a recovery wipe

[#12110](https://github.com/macro-inc/macro/pull/12110), merged 2026-11-25.

## Symptom

A local cache recovery wipe could silently lose queued mutations.

## Root cause

The mutation queue lived in the database the engine recreated after a crash.

## Fix

Before wiping, salvage the queue under its original IDs. Import it with a durable completion marker and report queue preservation separately from database recovery.

## How it was found

_not recorded_

## Prevention

Cover crash and queue retention in `crates/client/cache-turso/src/storage/queue_salvage/test.rs`, `crates/client/cache-wasm/src/shell/test/queue_salvage.rs`, and `queue-salvage.browser.e2e.ts`.

## Prior art

None found.

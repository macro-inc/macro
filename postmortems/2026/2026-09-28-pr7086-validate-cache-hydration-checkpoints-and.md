---
pr: 7086
title: "fix(command): validate cache hydration checkpoints and stabilize ranking"
date: 2026-09-28
area: "command"
crates:
  - "cache-core"
  - "cache-turso"
  - "cache-wasm"
  - "client"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/features/command/useCommandItems.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/util/freshSort.test.ts"
  - "apps/web/src/lib/core/util/freshSort.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/host/noop-host.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.ts"
  - "apps/web/src/lib/graphql-cache/host/types.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/fake-cache.engine-worker.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-coordinator-runtime.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "apps/web/src/lib/graphql-cache/worker/wasm-module.ts"
  - "apps/web/src/lib/graphql-cache/worker/worker-core.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/worker-core.ts"
  - "apps/web/src/lib/queries/history/graphql.ts"
  - "apps/web/src/lib/queries/history/tests/graphql.test.ts"
  - "apps/web/src/lib/queries/history/types.ts"
  - "apps/web/src/lib/queries/soup/backfill.test.tsx"
  - "apps/web/src/lib/queries/soup/backfill.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/history.graphql"
  - "apps/web/tauri/graphql_cache_plugin/src/commands.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/lib.rs"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "crates/client/README.md"
  - "crates/client/cache-core/src/engine.rs"
  - "crates/client/cache-core/src/engine/test.rs"
  - "crates/client/cache-core/src/search.rs"
  - "crates/client/cache-core/src/search/test.rs"
  - "crates/client/cache-turso/src/storage.rs"
  - "crates/client/cache-turso/src/storage/test.rs"
  - "crates/client/cache-turso/src/storage/test/search_projection.rs"
  - "crates/client/cache-wasm/Cargo.toml"
  - "crates/client/cache-wasm/src/shell.rs"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: backfilled
---

# fix(command): validate cache hydration checkpoints and stabilize ranking

[#7086](https://github.com/macro-inc/macro/pull/7086), merged 2026-09-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Cmd+K could omit channels after its GraphQL cache was replaced: hydration resumed a surviving localStorage cursor even though earlier pages were no longer stored. The cache index also used maximum activity time before pagination, which could put recently viewed items on later pages, while the GraphQL command path bypassed the menu's normal search ranking.

This change:

- Gives durable cache data a generation UUID shared by browser and native hosts. Backfill validates that generation before resuming and around each hydrated page; a mismatch clears the cursor/watermark and restarts the scan. Reset notifications restart active work without serving as the authority for checkpoint validity.
- Applies viewed-first browse ordering before pagination and upgrades existing derived search rows transactionally, preserving normalized records, the generation, and queued mutations.
- Preserves real viewed/updated timestamps, ranks cached and local candidates together, and uses deterministic ties with the command menu's relevance/recency/DM policy. No REST channel fallback is added.
- Updates the browser coordinator protocol to 5 and cache WASM to 0.6.27. Retains main's newer refresh-coalescing, loading, file-type, and DM-search fixes.

Validation after integrating main:

- 612 frontend tests across the cache/backfill and Quick Access/ranking/history suites.
- 150 cache-core, 83 cache-turso, and 29 native plugin tests.
- Frontend TypeScript check and `just check` (passes with warnings).
- Browser fixtures against the rebuilt 0.6.27 WASM: cache preservation/replacement, late tab, in-flight reset, and recovery without a reset subscriber; the saved old backfill still reproduces the missing channel. The 51-channel ordering fixture passes pagination, refresh, reopen, and search. These use real cache/menu components with fixture data and controlled application boundaries.

Native rollout requires a binary containing `graphql_cache_current_storage_generation` and a matching `MIN_NATIVE_BUILD` gate before delivering this frontend through the bundle updater.

The generation protects against resuming progress from a replaced dataset; it is not a record-completeness inventory. The controlled reproductions demonstrate the defect, but do not attribute every historical production report to it. The implementation keeps lifecycle/search policy in core, persistence mechanics in Turso, and WASM/native bindings thin; authorization policy is unchanged.

[Detailed engineering explainer and reproduction guide](https://macro-cmd-k-cache-explainer.synoet.chatgpt.site/) · [PDF](https://macro-cmd-k-cache-explainer.synoet.chatgpt.site/cmd-k-cache-fix.pdf)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/rank-command-search-items.test.ts`
- `apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts`
- `apps/web/src/lib/core/util/freshSort.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/graphql-cache/host/tauri-host.test.ts`
- `apps/web/src/lib/graphql-cache/host/worker-host.test.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/fake-cache.engine-worker.ts`
- `apps/web/src/lib/graphql-cache/worker/cache-coordinator-runtime.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts`
- `apps/web/src/lib/graphql-cache/worker/worker-core.test.ts`
- `apps/web/src/lib/queries/history/tests/graphql.test.ts`
- `apps/web/src/lib/queries/soup/backfill.test.tsx`

## Prior art

_not recorded_

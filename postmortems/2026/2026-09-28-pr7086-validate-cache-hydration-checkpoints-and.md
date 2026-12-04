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
source: enriched
---

# fix(command): validate cache hydration checkpoints and stabilize ranking

[#7086](https://github.com/macro-inc/macro/pull/7086), merged 2026-09-28.

## Symptom

Cmd+K could omit channels after the local GraphQL cache was replaced. Recently viewed entries could also rank below later pages of results.

## Root cause

Cache hydration reused a persisted cursor without checking that it belonged to the current cache. Search projection pagination used maximum activity time, and the GraphQL command path bypassed the existing ranker.

## Fix

Hydration validates a storage generation before resuming and around each page. The cache index orders browse results by views before pagination, and `rank-command-search-items.ts` scores both cached and local candidates with the menu's ranking policy.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/soup/backfill.test.tsx` and `apps/web/src/features/command/rank-command-search-items.test.ts` cover checkpoint and rank behavior. Cache storage projection coverage changes in `crates/client/cache-turso/src/storage/test/search_projection.rs`.

## Prior art

- [#6923](https://github.com/macro-inc/macro/pull/6923): Earlier command menu fix for missing results during cache refresh.

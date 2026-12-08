---
pr: 14916
title: "fix(graphql-cache): recover native cache after latched physical reset"
date: 2026-12-08
area: "graphql-cache"
crates:
  - "apps/web"
  - "graphql_cache_plugin"
  - "cache_core"
  - "cache_turso"
  - "cache_diff_fuzz"
paths:
  - "apps/web/src/lib/graphql-cache/host/tauri-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.ts"
  - "apps/web/src/lib/graphql-cache/telemetry-otel.test.ts"
  - "apps/web/src/lib/graphql-cache/telemetry-otel.ts"
  - "apps/web/tauri/graphql_cache_plugin/src/commands.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/commands/test.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/access.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/authority.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/calendar.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/idle.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/people.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/recovery.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/sync.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test/authority.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test/soup.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/lib.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/sync.rs"
  - "crates/local_cache/cache_core/src/engine.rs"
  - "crates/local_cache/cache_core/src/revision.rs"
  - "crates/local_cache/cache_diff_fuzz/build.rs"
  - "crates/local_cache/cache_diff_fuzz/src/fuzz_hooks.rs"
  - "crates/local_cache/cache_turso/src/driver.rs"
  - "crates/local_cache/cache_turso/src/storage.rs"
  - "crates/local_cache/cache_turso/src/storage/migration.rs"
severity: user-facing
source: written
---

# fix(graphql-cache): recover native cache after latched physical reset

[#14916](https://github.com/macro-inc/macro/pull/14916).

## Symptom

On Tauri desktop and mobile apps, calendar delta sync stopped picking up changes
and failed every ~30 s with `storage: physical cache reset required: transaction
outcome is uncertain` while cached reads kept serving stale data. Newly opened
tabs or reloads in the same native process also failed `graphql.cache_startup`
with the same error.

## Root cause

`open_cache` in `apps/web/tauri/graphql_cache_plugin/src/commands.rs` only
handled `PhysicalResetRequired` during initial startup when `CacheState.cache`
was empty. Once `EngineHandle` held an open `Engine<TursoStorage>`, a runtime
write error that latched `TursoStorage` with `TransactionOutcomeUncertain` never
triggered a physical reset; every subsequent command (including new-tab init
returning the existing handle) hit the latched store indefinitely.

## Fix

Added a lock-release recovery hook (`EngineState::recover_if_latched`) on
`EngineAccess` that checks `TursoStorage::latched_reason()` on release and,
when latched, performs at most one physical reset per native engine epoch
(capped at 10 consecutive resets without a committed write). Recovery cancels
active streamed sync, closes the latched handle, replaces and reopens the
database with the current schema, establishes a fresh authority generation,
emits `graphql-cache://storage-reset-required` (recorded in `tauri-host.ts` as
`graphql_cache.storage_reset_required` with browser-parity attributes and
once-per-epoch deduplication), and broadcasts `ops-affected`, `cache-changed`
(`revision: "0", reset: true`, resetting `latestObservedRevision`), and
`authority-changed`.

## How it was found

Datadog error spans on `service:web-app` for `calendar.delta_sync` and
`graphql.cache_startup` showed `storage: physical cache reset required:
transaction outcome is uncertain` persisting on Tauri darwin and iOS runtimes
after an initial `writeQuery` failure, whereas the browser worker host recovers
via coordinator-driven physical reset.

## Prevention

Added a native plugin regression test that injects an uncertain commit via
`cache_turso::migration_test_hooks::fail_next_commit()` and verifies one-time
physical reset, telemetry and invalidation events, new-tab startup, and resumed
calendar delta sync, plus a failure-path test for the one-reset-per-epoch rule
and TypeScript unit tests in `tauri-host.test.ts` and `telemetry-otel.test.ts`.

## Prior art

- [#10888](https://github.com/macro-inc/macro/pull/10888) bounded cache recovery
  restarts in the browser worker coordinator so persistent storage faults stop
  retrying instead of looping.
- [#11971](https://github.com/macro-inc/macro/pull/11971) made browser cache
  recovery retryable after coordinator restarts instead of leaving tabs stuck.
- [#12023](https://github.com/macro-inc/macro/pull/12023) ensured browser cache
  faults recover rather than disabling the cache until a reload.
- [#12110](https://github.com/macro-inc/macro/pull/12110) added queue salvage
  across browser physical recovery wipes (not yet ported to native `cache_turso`).
- [#14001](https://github.com/macro-inc/macro/pull/14001) preserved view
  authority state across cache transport recovery.

---
pr: 1330
title: "fix(db): prevent sqlx-core pool num_idle underflow that wedges maintenance"
date: 2026-12-12
area: "db"
crates:
  - "readonly_pool"
  - "workspace_hack"
  - "xtask_nextest_filter"
  - "xtask_workflows"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/platform/db/readonly_pool/Cargo.toml"
  - "crates/platform/db/readonly_pool/src/lib.rs"
  - "crates/platform/db/readonly_pool/src/test.rs"
  - "crates/workspace_hack/Cargo.toml"
  - "docs/development/rust.md"
  - "tooling/xtask/crates/xtask_nextest_filter/src/main.rs"
  - "tooling/xtask/crates/xtask_nextest_filter/src/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/code_check_cloud_storage.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/code_check_cloud_storage/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/check_sqlx_core_pool.sh"
  - "vendor/sqlx-core/Cargo.toml"
  - "vendor/sqlx-core/README-MACRO.md"
  - "vendor/sqlx-core/src/lib.rs"
  - "vendor/sqlx-core/src/pool/inner.rs"
paths_total: 114
severity: user-facing
source: written
---

# fix(db): prevent sqlx-core pool num_idle underflow that wedges maintenance

[#1330](https://github.com/macro-inc/macro-internal/pull/1330).

## Symptom

A SQLx connection pool's background maintenance task can spin at 100% CPU without yielding and hang service shutdown when connections are concurrently acquired and released while the idle queue drains to zero.

## Root cause

In published `sqlx-core 0.8.6`, `PoolInner::release` pushed the connection onto `idle_conns` and released its semaphore permit before calling `num_idle.fetch_add(1)`. A concurrent `try_acquire` / `pop_idle` could pop that connection and run `num_idle.fetch_sub(1)` while `num_idle` was `0`, wrapping `usize` to `usize::MAX`. The maintenance task's `for _ in 0..pool.num_idle()` loop then ran synchronously for ~10^19 iterations without yielding.

## Fix

Vendored `sqlx-core 0.8.6` under `vendor/sqlx-core` via `[patch.crates-io]` and backported `transact-rs/sqlx#4289`: `release` increments `num_idle` before pushing to `idle_conns`, `pop_idle` uses a saturating `fetch_update` decrement, and `spawn_maintenance_tasks` caps its sweep count at `max_connections`.

## How it was found

Upstream bug report (`transact-rs/sqlx#3645`, fixed by `#4289`) verified locally against unpatched `sqlx-core 0.8.6` with a multi-threaded `try_acquire`/`release` stress test that reproduced `num_idle == usize::MAX` in ~0.35s.

## Prevention

Added multi-threaded stress tests in `crates/platform/db/readonly_pool/src/test.rs` and `vendor/sqlx-core/src/pool/inner.rs`, wired `check_sqlx_core_pool.sh` into PR CI (`code_check_cloud_storage`), and taught `xtask_nextest_filter` to map changes in non-workspace vendored path crates to their workspace dependents.

## Prior art

- [#11886](https://github.com/macro-inc/macro/pull/11886) `postmortems/2026/2026-11-25-pr11886-roll-back-a-transaction-whose-begin-is-dropped.md`: established the `[patch.crates-io]` vendoring pattern (`vendor/sqlx-postgres`, `workspace_hack`, `README-MACRO.md`, `docs/development/rust.md`, `-Dwarnings` allows, PII email stripping) and guarding vendored fixes with workspace regression tests.
- [#12823](https://github.com/macro-inc/macro/pull/12823) `postmortems/2026/2026-12-01-pr12823-stop-cancelled-requests-leaking-database-pool.md`: avoided bundling unrelated `sqlx-core` changes by keeping each vendored patch minimal and scoped.

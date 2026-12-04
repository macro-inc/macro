---
pr: 7838
title: "fix(cache): close gaps left by merging main into #7512"
date: 2026-10-09
area: "cache"
crates:
  - "cache-turso"
  - "cache-wasm"
  - "client"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "crates/client/cache-turso/src/storage.rs"
  - "crates/client/cache-turso/tests/shared_conformance/calendar_points.rs"
  - "crates/client/cache-wasm/Cargo.toml"
  - "crates/client/cache-wasm/src/shell.rs"
  - "crates/client/cache-wasm/src/shell/test.rs"
severity: user-facing
source: backfilled
---

# fix(cache): close gaps left by merging main into #7512

[#7838](https://github.com/macro-inc/macro/pull/7838), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `cargo test -p cache-turso`: 109 passed. The new conformance test fails on Turso without the fix.
- wasm tests in Chrome (`cargo test --target wasm32-unknown-unknown -p cache-wasm --lib`, filtered): the new test and the existing conversion tests pass. The new test fails without the fix.
- `bunx vitest run src/lib/graphql-cache`: 740 passed, with no expected failures left.
- Chromium functional tests: 32 passed, with the wasm rebuilt.
- Web type check passes. Biome on changed files is clean. clippy with `-D warnings` is clean for cache-turso and cache-wasm (host and wasm32), and `cargo fmt` is clean.

## Prior art

_not recorded_

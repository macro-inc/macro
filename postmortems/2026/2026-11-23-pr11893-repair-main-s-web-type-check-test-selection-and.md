---
pr: 11893
title: "fix(ci): repair main's web type check, test selection and wasm builds"
date: 2026-11-23
area: "ci"
crates:
  - "web"
paths:
  - "apps/web/scripts/cached-wasm-build.sh"
  - "apps/web/src/features/agents-view/browser-test/new-conversation.tsx"
  - "tooling/xtask/crates/xtask_nextest_filter/determinator.toml"
severity: ci
source: backfilled
---

# fix(ci): repair main's web type check, test selection and wasm builds

[#11893](https://github.com/macro-inc/macro/pull/11893), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Two checks fail on `main` for every PR whose diff selects them, and the end-to-end suites fail on any PR that changes a wasm package's cache key.

- `Web App / Typecheck`: the new-conversation browser fixture (#11618) still imports `ChannelsContextProvider`, which #11829 replaced with `ChannelDirectoryProvider` while #11618 was in review.
- `Cloud Storage / test`: `embedded_asset_packages_match_source_references` fails because the cache differential fuzzer (#11747) reads `static_assets/schema.graphql` and the determinator's `static_assets` rule does not list it. It runs whenever a PR selects every test, for example one that touches `Cargo.lock`.
- The channels and email end-to-end stack builds: CI jobs set `RUSTFLAGS=... -C link-arg=-fuse-ld=mold`, which wasm32 builds inherit and `rust-lld` rejects (`unknown argument: -fuse-ld=mold`). A job builds a wasm package only on a cache miss, so the stack fails to build for any PR that changes the root manifest or a wasm crate's slice of `Cargo.lock`.

## Fix

- `apps/web/src/features/agents-view/browser-test/new-conversation.tsx`: wrap the fixture in `ChannelDirectoryProvider` with an empty static directory, as the other browser fixtures do.
- `tooling/xtask/crates/xtask_nextest_filter/determinator.toml`: add `cache-diff-fuzz` to the `static_assets` rule.
- `apps/web/scripts/cached-wasm-build.sh`: drop the mold link argument from `RUSTFLAGS` before running a wasm build. The cache key does not read `RUSTFLAGS`, so no existing cache entry changes key.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/browser-test/new-conversation.tsx`

## Prior art

_not recorded_

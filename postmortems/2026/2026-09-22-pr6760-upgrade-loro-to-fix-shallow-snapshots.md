---
pr: 6760
title: "fix(collaboration): upgrade Loro to fix shallow snapshots"
date: 2026-09-22
area: "collaboration"
crates:
  - "collaboration"
  - "sync-service"
paths:
  - "Cargo.lock"
  - "bun.lock"
  - "nix-support/node_modules-hashes.json"
  - "package.json"
  - "packages/collaboration/src/collab/snapshot.test.ts"
  - "services/sync-service/Cargo.toml"
  - "services/sync-service/src/state.rs"
  - "services/sync-service/src/state/test.rs"
severity: user-facing
source: enriched
---

# fix(collaboration): upgrade Loro to fix shallow snapshots

[#6760](https://github.com/macro-inc/macro/pull/6760), merged 2026-09-22.

## Symptom

A shallow collaboration snapshot could export successfully and fail to reopen with a shallow-history start-version error.

## Root cause

The older Loro libraries could produce invalid shallow roots for concurrent histories.

## Fix

The web workspace upgrades `loro-crdt` to 1.16.3 and the sync service upgrades Rust `loro` to 1.16.2. Both versions include the upstream shallow-root fix.

## How it was found

_not recorded_

## Prevention

`packages/collaboration/src/collab/snapshot.test.ts` and `services/sync-service/src/state/test.rs` add concurrent-history snapshot, import, and compaction coverage.

## Prior art

None found.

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
source: backfilled
---

# fix(collaboration): upgrade Loro to fix shallow snapshots

[#6760](https://github.com/macro-inc/macro/pull/6760), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Concurrent collaboration histories could export a shallow snapshot successfully and then fail to reopen it with “You cannot switch a document to a version before the shallow history's start version.” Upgrade `loro-crdt` from 1.13.7 to 1.16.3 and Rust `loro` from 1.13.7 to 1.16.2 to pick up the upstream shallow-root fix: https://github.com/loro-dev/loro/pull/1104 (reported in https://github.com/loro-dev/loro/issues/1095).

Normal snapshot compaction stays enabled. Add synthetic JavaScript and Rust regressions covering 1–9 independent branches, snapshot import and resumed synchronization, and compaction of shared history with concurrent heads. The patch changes dependencies and tests only, including a test-only Rust module declaration.

Validation:

- 241 collaboration tests, 600 Markdown/Drive/Sheets tests, and 28 sync-service tests pass on the rebased branch.
- `just check`, web and collaboration TypeScript checking, and the production web build pass.
- The affected document reproduces the failure on 1.13.7 and roundtrips on 1.16.3 with matching state and version; the compact snapshot is 205,810 bytes versus 247,932 bytes for the full snapshot. The document fixture is not committed.
- Verified old/new JavaScript clients and Rust/JavaScript snapshot interoperability, including bidirectional updates.
- Browser smoke verification could not be repeated because the browser connection is unavailable.

This prevents new invalid snapshots from this export bug; it does not repair invalid snapshot bytes already persisted by an older version.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/collaboration/src/collab/snapshot.test.ts`

## Prior art

_not recorded_

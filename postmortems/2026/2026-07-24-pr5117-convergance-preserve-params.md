---
pr: 5117
title: "fix(collab): convergance + preserve params"
date: 2026-07-24
area: "collab"
crates:
  - "collaboration"
  - "web"
paths:
  - "apps/web/src/features/command/Launcher.tsx"
  - "packages/collaboration/src/collab/engine.test.ts"
  - "packages/collaboration/src/collab/engine.ts"
  - "packages/collaboration/src/collab/manager-integration.test.ts"
  - "packages/collaboration/src/collab/manager.ts"
  - "packages/collaboration/src/collab/snapshot-store.ts"
  - "packages/collaboration/src/collab/testing.ts"
  - "packages/collaboration/src/sync-service/source.test.ts"
  - "packages/collaboration/src/sync-service/source.ts"
severity: user-facing
source: enriched
---

# fix(collab): convergance + preserve params

[#5117](https://github.com/macro-inc/macro/pull/5117), merged 2026-07-24.

## Symptom

Collaborative documents could fail to converge with the server on startup.

## Root cause

The `SyncEngine` startup path subscribed to the live source without running the new server convergence flow or managing old listeners across lifecycles.

## Fix

Run convergence on start, manage listener teardown, and use generation tracking to fence stale work. Adjust the manager, snapshot store and sync source to support startup recovery, and remove `preserveParams` from launcher create calls.

## How it was found

_not recorded_

## Prevention

Add coverage in `packages/collaboration/src/collab/engine.test.ts`, `manager-integration.test.ts` and `packages/collaboration/src/sync-service/source.test.ts` for the changed startup and sync behavior.

## Prior art

None found.

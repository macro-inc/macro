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
source: backfilled
---

# fix(collab): convergance + preserve params

[#5117](https://github.com/macro-inc/macro/pull/5117), merged 2026-07-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **fix(collaboration): restore startup convergence**
- **fix(collab): convergence, preserveParams**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/collaboration/src/collab/engine.test.ts`
- `packages/collaboration/src/collab/manager-integration.test.ts`
- `packages/collaboration/src/sync-service/source.test.ts`

## Prior art

_not recorded_

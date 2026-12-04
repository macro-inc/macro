---
pr: 6023
title: "fix(block-agent): poll Cursor external url through a bounded query"
date: 2026-08-28
area: "block-agent"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/AgentSessionContext.tsx"
  - "apps/web/src/features/block-agent/context/create-agent-session-feed.test.ts"
  - "apps/web/src/features/block-agent/context/create-agent-session-feed.ts"
  - "apps/web/src/lib/queries/agent-session/session.ts"
severity: user-facing
source: backfilled
---

# fix(block-agent): poll Cursor external url through a bounded query

[#6023](https://github.com/macro-inc/macro/pull/6023), merged 2026-08-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Open in Cursor button needs the session's provider url, which Cursor only mints inside the first prompt. The feed used to re-GET the snapshot from a createEffect once a turn settled — minutes late, and latched off on a url-less external row.

Move that compensating read into a TanStack Query (2s × 15) in the queries package and apply the result onto the feed from the session provider. A nested Suspense plus an isSuccess gate keep the poll from taking the block orchestrator's LoadingBlock boundary.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/context/create-agent-session-feed.test.ts`

## Prior art

_not recorded_

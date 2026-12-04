---
pr: 6111
title: "Fix duplicate messages in agent sessions on first open"
date: 2026-09-01
area: "unknown"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/agent-session/session-fold.test.ts"
  - "apps/web/src/lib/queries/agent-session/session-fold.ts"
severity: user-facing
source: backfilled
---

# Fix duplicate messages in agent sessions on first open

[#6111](https://github.com/macro-inc/macro/pull/6111), merged 2026-09-01.

## Symptom

When an agent session is created and opened, the user's message appears twice in the agent session UI. Refreshing the page fixes the issue, but this is a poor user experience.

## Root cause

The bug was in the `acquireAgentSessionFold` function in `session-fold.ts`. The sequence of events that caused duplicates:

1. `onChange` callback is registered as a sink **before** opening starts
2. During `open()`, if any realtime entries arrive and get buffered, they're replayed via `push()` which calls all registered sinks
3. The `onChange` callback receives those messages and inserts them into the UI
4. Then `sessionMessages()` returns a snapshot with ALL messages (including the buffered ones just pushed)
5. The caller processes the snapshot again, causing duplicate messages in the UI

## Fix

Moved sink registration to **after** the fold opening completes and the snapshot is retrieved. Now the flow is:

1. Opening starts with no sinks registered
2. Buffered entries update the worker machine but don't notify any sinks (none registered yet)
3. Snapshot is retrieved (includes all messages including replayed ones)
4. Sinks are registered for future updates
5. Snapshot is returned to caller - messages appear exactly once

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/agent-session/session-fold.test.ts`

## Prior art

_not recorded_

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
source: enriched
---

# Fix duplicate messages in agent sessions on first open

[#6111](https://github.com/macro-inc/macro/pull/6111), merged 2026-09-01.

## Symptom

The user's message could appear twice when a newly created agent session first opened.

## Root cause

In `acquireAgentSessionFold`, the subscriber was registered before buffered realtime entries replayed. The subscriber then received those entries again in the initial snapshot.

## Fix

Register the sinks after opening the fold and capturing the snapshot in `session-fold.ts`. Buffered entries arrive once in the snapshot and later updates still reach the sink.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/agent-session/session-fold.test.ts` checks buffered replay is in the initial snapshot without a duplicate sink callback.

## Prior art

None found.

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
source: enriched
---

# fix(block-agent): poll Cursor external url through a bounded query

[#6023](https://github.com/macro-inc/macro/pull/6023), merged 2026-08-28.

## Symptom

The Open in Cursor button could remain unavailable long after a session's first prompt started.

## Root cause

The feed refreshed the session snapshot only after a turn settled and could latch off after receiving an external-session row without a URL.

## Fix

`AgentSessionContext.tsx` uses `useAgentSessionExternalUrlQuery` to poll every two seconds for up to 15 attempts and applies the result to the feed. A nested Suspense boundary and success check isolate the polling read.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-agent/context/create-agent-session-feed.test.ts` removes the previous feed refresh coverage.

## Prior art

None found.

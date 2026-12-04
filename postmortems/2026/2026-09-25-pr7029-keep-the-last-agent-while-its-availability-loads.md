---
pr: 7029
title: "fix(agents): keep the last agent while its availability loads"
date: 2026-09-25
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/queries/agent-roster-source.ts"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/home/home-agent-composer.test.tsx"
  - "apps/web/src/features/home/home-agent-composer.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): keep the last agent while its availability loads

[#7029](https://github.com/macro-inc/macro/pull/7029), merged 2026-09-25.

## Symptom

On Home (`/app/inbox`), the composer moves shortly after it appears.

`NewChatPage` restores the most recent agent only if the roster marks it available. Cursor stays unavailable until the Cursor key status loads: that query's `NOT_CONNECTED` placeholder reads as disconnected. Paired agents stay unavailable until the runtimes load. Until then the selection falls back to Macro, so Home paints the compact "What should we work on?" composer. It then swaps to the last agent's coding layout: "What should we build?", an expanded two-row composer and the repository drawer. The surface animates from 49px to 122px.

## Root cause

_not recorded_

## Fix

The roster source exposes `availabilityLoading` (runtimes pending, or Cursor status still on its placeholder). While availability or the saved agents are loading, `NewChatPage` keeps the most recent choice instead of skipping it. Once availability is known, an agent that really is unavailable is still skipped, as before.

Home and the Agents view both pass the new signal.

## How it was found

_not recorded_

## Prevention

- New `NewChatPage` test: the most recent agent is kept while its connection status loads. It fails on `main`.
- `agents-view` and `home-agent-composer` suites pass (143 tests).
- Browser (local dev, `/app/inbox`, recent agent = Cursor):
  - `main`: paints compact as Macro at 2.65s, flips to Cursor at 2.80s, and the surface animates 0→122px until 3.0s.
  - This branch: paints once as Cursor, expanded, `surfH=122`, and doesn't move.
- `just check` passes.

## Prior art

_not recorded_

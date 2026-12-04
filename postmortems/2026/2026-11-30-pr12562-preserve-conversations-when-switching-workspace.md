---
pr: 12562
title: "fix(agents): preserve conversations when switching workspace tabs"
date: 2026-11-30
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/phone-list.tsx"
  - "apps/web/src/features/agents-view/route-views.test.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.test.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): preserve conversations when switching workspace tabs

[#12562](https://github.com/macro-inc/macro/pull/12562), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Switching Agents workspace destinations recreated the conversation source,
lost list scroll positions, and left conversation URLs behind management
pages. Returning through navigation could show a previously selected session.

## Fix

- Keep Routines on the shared workspace mount and navigate sidebar destinations
  in the current pane on desktop and phone.
- Apply page and creation intents from the committed history entry instead of
  leaving a conversation URL behind or navigating again during restoration.
- Retain independent phone Conversations and Archived scroll positions.
- Extend existing navigation regressions and update the Agents guides.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/route-views.test.tsx`
- `apps/web/src/features/agents-view/views/AgentsView.test.tsx`

## Prior art

_not recorded_

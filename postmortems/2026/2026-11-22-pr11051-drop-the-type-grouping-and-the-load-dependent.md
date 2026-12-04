---
pr: 11051
title: "fix(agents): drop the Type grouping and the load-dependent Recent count"
date: 2026-11-22
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
  - "apps/web/src/features/agents-view/components/ConversationListControls.tsx"
  - "apps/web/src/features/agents-view/core/conversation-filters.test.ts"
  - "apps/web/src/features/agents-view/core/conversation-filters.ts"
  - "apps/web/src/features/agents-view/primitives/conversation-list-view.test.ts"
  - "apps/web/src/features/agents-view/primitives/conversation-list-view.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): drop the Type grouping and the load-dependent Recent count

[#11051](https://github.com/macro-inc/macro/pull/11051), merged 2026-11-22.

## Symptom

_not recorded_

## Root cause

https://macro.com/app/task/01a1e843-a598-79a5-a3bc-45cf38b254dd

## Fix

The Agents sidebar's Group menu now offers Status and None (Type stays a filter, and a saved Type grouping falls back to Status). Status keeps counts on Needs you and Working, drops the load-dependent counts on Recent and Archived, and shows no heading when everything loaded is Recent.

## How it was found

_not recorded_

## Prevention

Unit tests cover the uncounted Recent, an all-Recent list without headings, a lone Needs you heading, the uncounted Archived header, and the saved-Type fallback; screenshots below are from a local preview of this branch against the dev backend.

## Prior art

_not recorded_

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
source: enriched
---

# fix(agents): drop the Type grouping and the load-dependent Recent count

[#11051](https://github.com/macro-inc/macro/pull/11051), merged 2026-11-22.

## Symptom

The Agents sidebar could show a Recent count based only on loaded rows, and its Type grouping duplicated the Type filter.

## Root cause

`groupConversations` emitted counts for each loaded group and supported both status and type grouping.

## Fix

`conversation-filters.ts` keeps counts for Needs you and Working and omits the heading when Recent is the only group. `ConversationListControls.tsx` removes Type grouping, and `conversation-list-view.ts` maps a saved Type choice to Status.

## How it was found

A report showed an all-Recent list with a Recent 500 heading.

## Prevention

`conversation-filters.test.ts`, `conversation-list-view.test.ts`, and `AgentsSidebar.test.tsx` cover headings and saved grouping fallback.

## Prior art

None found.

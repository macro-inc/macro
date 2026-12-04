---
pr: 11234
title: "fix(agents): add keyboard navigation to conversation list and search"
date: 2026-11-18
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/features/agents-view/components/AgentSessionRow.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
  - "apps/web/src/features/agents-view/views/AgentSessionListItem.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(agents): add keyboard navigation to conversation list and search

[#11234](https://github.com/macro-inc/macro/pull/11234), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The Agents sidebar's conversation list had no keyboard navigation, so its search field could not hand the keyboard to the results the way Home's, Chat's and the list views' fields do: ArrowDown stayed in the field.

## Fix

- The list runs on the shared list controller and `useListInteractions`, like Home and Chat: `j`/`k` and the arrows walk the rows of the open sections in screen order (Open PRs, the conversation groups, Archived), `Home`/`End` jump to the ends, the focused row takes the hover fill and scrolls into view, and moving near the end loads the next page.
- `Enter` opens the focused conversation through the same path as a click, and `Shift+Enter` as a shift-click (new split); a conversation already open in another split is reused, as before.
- The header field is now `ViewSidebar.Search`: ArrowDown and Enter move to the first result, Escape leaves the field with the query, and Escape in the list clears it. The field stays open while a query is set.
- The list root (the sidebar content) holds DOM focus and points at the focused row's button with `aria-activedescendant`, as Chat's rail does. A row reached with Tab is where `j`/`k` continue from.
- `onOpenConversation` takes a `newSplit` flag instead of the mouse event, so keyboard and pointer opens share one path.
- A conversation that arrives twice (overlapping pages, possibly in two states) lists once, as the last copy received, before grouping; the old action controller de-duplicated the same way, and the list controller refuses duplicate keys.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx`

## Prior art

_not recorded_

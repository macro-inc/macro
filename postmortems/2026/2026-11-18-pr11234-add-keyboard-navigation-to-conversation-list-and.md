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
source: enriched
---

# fix(agents): add keyboard navigation to conversation list and search

[#11234](https://github.com/macro-inc/macro/pull/11234), merged 2026-11-18.

## Symptom

ArrowDown stayed in the Agents sidebar search field because the conversation list lacked keyboard navigation.

## Root cause

The sidebar used a plain search field and did not connect conversation rows to the shared list controller.

## Fix

The sidebar uses `ViewSidebar.Search`, the list controller, and `useListInteractions`. Arrow keys and J/K move focus through open sections, and Enter opens the selected conversation using the existing click path.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx` covers search handoff and keyboard navigation.

## Prior art

None found.

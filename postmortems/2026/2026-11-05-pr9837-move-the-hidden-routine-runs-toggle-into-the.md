---
pr: 9837
title: "fix(agents): move the hidden routine runs toggle into the filter menu"
date: 2026-11-05
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
  - "apps/web/src/features/agents-view/components/ConversationListControls.tsx"
  - "apps/web/src/lib/i18n/locales/en/view-menus.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(agents): move the hidden routine runs toggle into the filter menu

[#9837](https://github.com/macro-inc/macro/pull/9837), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

The Conversations header on the Agents list had an unlabeled clock button with the same icon as Routines. Touch has no tooltips, so on iOS it read as a link to Routines, but it only toggled hidden routine runs in the list.

## Fix

- Move the toggle into the **Filter conversations** menu as a labelled **Show hidden routine runs** checkbox, on desktop and touch.
- Count it on the filter badge while it is on, and reset it with **Clear filters**.
- Update the agent guide.

Macro agent session: https://macro.com/app/agent/1c129c44-615c-5735-a6eb-69b546d4db41

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx`

## Prior art

_not recorded_

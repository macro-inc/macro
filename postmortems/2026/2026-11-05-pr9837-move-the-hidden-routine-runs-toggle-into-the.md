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
source: enriched
---

# fix(agents): move the hidden routine runs toggle into the filter menu

[#9837](https://github.com/macro-inc/macro/pull/9837), merged 2026-11-05.

## Symptom

The unlabeled clock control in the Agents conversation list looked like a Routines navigation button on iOS.

## Root cause

`ConversationListControls.tsx` exposed a standalone icon toggle with no visible label on touch.

## Fix

The control becomes a labeled checkbox in the conversation filter menu on desktop and touch. It counts toward the filter badge and resets with Clear filters.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx` covers the conversation filter control.

## Prior art

None found.

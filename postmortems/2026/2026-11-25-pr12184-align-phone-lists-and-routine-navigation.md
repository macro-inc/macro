---
pr: 12184
title: "fix(agents): align phone lists and routine navigation"
date: 2026-11-25
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/components/phone-list-leading.tsx"
  - "apps/web/src/features/agents-view/components/phone-list-section.tsx"
  - "apps/web/src/features/agents-view/phone-list.test.tsx"
  - "apps/web/src/features/agents-view/phone-list.tsx"
  - "apps/web/src/features/agents-view/views/shared/phone-conversation-row/phone-conversation-row.tsx"
  - "apps/web/src/features/routines/components/routine-card.tsx"
  - "apps/web/src/features/routines/components/routine-row.tsx"
  - "apps/web/src/features/routines/components/routine-sub-routines.tsx"
  - "apps/web/src/features/routines/components/routines-list.test.tsx"
  - "apps/web/src/features/routines/components/routines-list.tsx"
  - "apps/web/src/features/routines/core/routine-describe-trigger.test.ts"
  - "apps/web/src/features/routines/core/routine-triggers.ts"
  - "apps/web/src/features/routines/core/types.ts"
  - "apps/web/src/features/routines/primitives/routines-list.test.ts"
  - "apps/web/src/features/routines/primitives/routines-list.ts"
  - "apps/web/src/features/routines/routines-page.tsx"
  - "apps/web/src/features/routines/views/mobile/routines-list-header.test.tsx"
  - "apps/web/src/features/routines/views/routine-detail.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): align phone lists and routine navigation

[#12184](https://github.com/macro-inc/macro/pull/12184), merged 2026-11-25.

## Symptom

Phone conversation headings and rows did not line up. Routines displayed an empty title pill and joined multiple triggers into a long label.

## Root cause

The conversation sections used different gutters, and the Routines mobile header supplied a placeholder title even when it already owned navigation.

## Fix

The Agents phone list shares a leading inset and slot across headings and rows. The Routines mobile header omits the empty title, and trigger summaries show the first trigger plus a remaining count.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/phone-list.test.tsx` and the Routines list, trigger, and mobile header tests cover the affected layouts and summaries.

## Prior art

- [#12030](https://github.com/macro-inc/macro/pull/12030): Updated placement of conversation section headings.

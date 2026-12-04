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
source: backfilled
---

# fix(agents): align phone lists and routine navigation

[#12184](https://github.com/macro-inc/macro/pull/12184), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Phone conversation sections used different horizontal gutters, so their headings and leading status slots did not align. Routines also rendered an empty title island beside its navigation. Multiple routine triggers were flattened into dot-separated labels.

## Fix

One section-stack gutter plus the shared inner inset places every phone leading edge at 24px. Headings and conversation rows share a fixed-width leading slot. Routines contributes no placeholder title when its mobile header owns navigation. Trigger summaries show the first trigger and a remaining count, with complete descriptions retained for search and tooltips.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/phone-list.test.tsx`
- `apps/web/src/features/routines/components/routines-list.test.tsx`
- `apps/web/src/features/routines/core/routine-describe-trigger.test.ts`
- `apps/web/src/features/routines/primitives/routines-list.test.ts`
- `apps/web/src/features/routines/views/mobile/routines-list-header.test.tsx`

## Prior art

_not recorded_

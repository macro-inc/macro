---
pr: 13281
title: "fix(agents): count only added teammates, one invite on the phone list, no internal schedules in the status line"
date: 2026-12-03
area: "agents"
crates:
  - "teammate"
  - "web"
paths:
  - "apps/web/src/features/agents-view/browser-test/teammate-agents/teammate-agents.browser.e2e.ts"
  - "apps/web/src/features/agents-view/phone-list.test.tsx"
  - "apps/web/src/features/agents-view/phone-list.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.test.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/agents-sidebar/teammate-agents-section.tsx"
  - "docs/agent-guide/ai-chat.md"
  - "packages/teammate/behavior/index.ts"
severity: user-facing
source: enriched
---

# fix(agents): count only added teammates, one invite on the phone list, no internal schedules in the status line

[#13281](https://github.com/macro-inc/macro/pull/13281), merged 2026-12-03.

## Symptom

The Agents section counted an unfinished invitation, the phone list showed two invite
controls, and an idle agent could surface its own maintenance schedule.

## Root cause

The section counted draft rows, phone creation ignored whether the teammates section
provided invite, and the idle status filter only excluded one standing schedule.

## Fix

`apps/web/src/features/agents-view/views/agents-sidebar/teammate-agents-section.tsx`
counts added teammates. `phone-list.tsx` and `AgentsView.tsx` use the teammate invite
capability to show one invite control. `packages/teammate/behavior/index.ts` excludes
every standing schedule from the idle line.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/phone-list.test.tsx` covers the single phone invite
control. `browser-test/teammate-agents/teammate-agents.browser.e2e.ts` checks that an
invitation draft does not increase the count.

## Prior art

None found.

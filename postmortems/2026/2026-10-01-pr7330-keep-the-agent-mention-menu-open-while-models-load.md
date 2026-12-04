---
pr: 7330
title: "fix(web): keep the agent mention menu open while models load"
date: 2026-10-01
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/queries/composer-models.test.ts"
  - "apps/web/src/features/agents-view/queries/composer-models.ts"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/block-automation/component/AutomationComposer.test.tsx"
  - "apps/web/src/features/block-automation/views/routine-execution-picker.test.tsx"
severity: user-facing
source: enriched
---

# fix(web): keep the agent mention menu open while models load

[#7330](https://github.com/macro-inc/macro/pull/7330), merged 2026-10-01.

## Symptom

The Agents composer mention menu closed when model discovery finished if the user had already started typing a mention.

## Root cause

`composer-models.ts` read a resource from `useQueries`. Its update suspended the composer boundary, detaching the editor and losing the trigger.

## Fix

The composer switches to a single `useAgentModelsQuery` and reads its data after success. Disabled discovery uses a placeholder query target.

## How it was found

_not recorded_

## Prevention

`composer-models.test.ts` and `NewChatPage.test.tsx` update coverage and mocks for the single discovery query.

## Prior art

None found.

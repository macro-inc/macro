---
pr: 4801
title: "fix(ai): exclude current chat from open context"
date: 2026-07-14
area: "ai"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/input/buildRequest.ts"
  - "apps/web/src/lib/core/component/AI/constant/openEntitiesPrompt.test.ts"
  - "apps/web/src/lib/core/component/AI/constant/openEntitiesPrompt.ts"
  - "apps/web/src/lib/core/component/AI/constant/prompts.ts"
severity: user-facing
source: backfilled
---

# fix(ai): exclude current chat from open context

[#4801](https://github.com/macro-inc/macro/pull/4801), merged 2026-07-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes Macro task 019f6115-6905-78bb-9fc8-59498a1d2798 by excluding the active chat from its own open-entity context.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/AI/constant/openEntitiesPrompt.test.ts`

## Prior art

_not recorded_

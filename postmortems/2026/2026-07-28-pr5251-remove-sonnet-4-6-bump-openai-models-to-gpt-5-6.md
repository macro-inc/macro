---
pr: 5251
title: "fix(ai): remove sonnet 4.6, bump openai models to gpt-5.6"
date: 2026-07-28
area: "ai"
crates:
  - "macro_db_client"
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/input/ModelSelector.test.tsx"
  - "apps/web/src/lib/core/component/AI/constant/model.test.ts"
  - "apps/web/src/lib/core/component/AI/constant/model.ts"
  - "apps/web/src/lib/core/component/AI/util/storage.test.ts"
  - "crates/macro_db_client/migrations/20260728161706_seed_gpt_5_6_pricing.sql"
severity: user-facing
source: backfilled
---

# fix(ai): remove sonnet 4.6, bump openai models to gpt-5.6

[#5251](https://github.com/macro-inc/macro/pull/5251), merged 2026-07-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Removes Sonnet 4.6 from the frontend chat model selector and bumps the OpenAI models to gpt-5.6 / gpt-5.6-mini in the frontend and ai_pricing seed data (macro-2686).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/AI/component/input/ModelSelector.test.tsx`
- `apps/web/src/lib/core/component/AI/constant/model.test.ts`
- `apps/web/src/lib/core/component/AI/util/storage.test.ts`

## Prior art

_not recorded_

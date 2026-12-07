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
source: enriched
---

# fix(ai): remove sonnet 4.6, bump openai models to gpt-5.6

[#5251](https://github.com/macro-inc/macro/pull/5251), merged 2026-07-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The chat model configuration removes Sonnet 4.6 and switches the OpenAI choices to GPT-5.6 and GPT-5.6 mini. `20260728161706_seed_gpt_5_6_pricing.sql` adds pricing rows for the new IDs.

## How it was found

_not recorded_

## Prevention

`ModelSelector.test.tsx`, `constant/model.test.ts`, and `util/storage.test.ts` update assertions for selection, eligibility, and saved models.

## Prior art

None found.

---
pr: 8214
title: "fix(home): request AI models inside the user's plan"
date: 2026-10-20
area: "home"
crates:
  - "ai_projections"
  - "chat"
  - "document_cognition_service"
  - "sdk"
  - "sdk-docs"
  - "src"
  - "web"
paths:
  - ".agents/rules/web/data.md"
  - "apps/web/src/features/home/components/home-suggestions.test.tsx"
  - "apps/web/src/features/home/components/home-suggestions.tsx"
  - "apps/web/src/features/home/use-home-recommendations.ts"
  - "apps/web/src/features/routines/routine-creator.test.tsx"
  - "apps/web/src/features/routines/routine-creator.tsx"
  - "apps/web/src/features/routines/routine-detail.test.tsx"
  - "apps/web/src/features/routines/routine-detail.tsx"
  - "apps/web/src/lib/core/component/AI/constant/model.ts"
  - "apps/web/src/lib/queries/ai/createHomeRecommendations.ts"
  - "apps/web/src/lib/queries/ai/homeRecommendations.ts"
  - "apps/web/src/lib/queries/ai/projection.ts"
  - "apps/web/src/lib/queries/ai/tests/createHomeRecommendations.test.ts"
  - "apps/web/src/lib/queries/ai/tests/homeRecommendations.test.ts"
  - "apps/web/src/lib/queries/ai/tests/projection.test.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/freeTierModel.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/ai_projections/src/domain/ai_projection_service.rs"
  - "crates/chat/AGENTS.md"
  - "crates/chat/src/domain/models/mod.rs"
  - "crates/chat/src/domain/models/model_access.rs"
  - "docs/agent-guide/home.md"
  - "packages/sdk-docs/reference/generated/cognition/types.gen/README.md"
  - "packages/sdk-docs/reference/generated/cognition/types.gen/type-aliases/FreeTierModel.md"
  - "packages/sdk/generated/cognition/index.ts"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
  - "rules/ast-grep/ts-no-hardcoded-model-id.yml"
  - "rules/ast-grep/tsx-no-hardcoded-model-id.yml"
  - "services/document_cognition_service/src/api/swagger.rs"
  - "services/document_cognition_service/src/api/swagger/test.rs"
severity: user-facing
source: backfilled
---

# fix(home): request AI models inside the user's plan

[#8214](https://github.com/macro-inc/macro/pull/8214), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Since #7621 (Oct 6), free users can only use Gemini Flash. Home "Recommended" still asked for Claude Haiku (a hardcoded `FAST_MODEL` in `createHomeRecommendations.ts`), so every free user's request failed with 403 "professional features required", and "Try again" sent the same refused request again. Production APM still shows about 660–680 of these 403s a day through Oct 16, which matches the roughly 626 free web users exposed in the weekly bug report.

The root cause is that the frontend copied model ids by hand, so the copies drifted when the backend's tier rules changed.

## Fix

```
chat::FREE_MODEL ──utoipa──▶ FreeTierModel schema (openapi.json)
        │                              │ gen-api
        │ test: equal                  ▼
ai_projections::FREE_TIER_MODELS   generated/schemas/freeTierModel.ts
                                       │
                                       ▼
                     model.ts: FREE_MODELS / FREE_DEFAULT_MODEL
                                       │
           Home fast projection, DATABASE_MODEL, defaultModelForPlan
```

The backend's free tier is now published as an OpenAPI enum, and the web client generates its free tier from it. Every frontend model choice goes through the plan helpers in `@core/component/AI/constant`, and an ast-grep rule rejects hardcoded `provider/model` ids anywhere else.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/components/home-suggestions.test.tsx`
- `apps/web/src/features/routines/routine-creator.test.tsx`
- `apps/web/src/features/routines/routine-detail.test.tsx`
- `apps/web/src/lib/queries/ai/tests/createHomeRecommendations.test.ts`
- `apps/web/src/lib/queries/ai/tests/homeRecommendations.test.ts`
- `apps/web/src/lib/queries/ai/tests/projection.test.ts`

## Prior art

_not recorded_

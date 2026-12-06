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
source: enriched
---

# fix(home): request AI models inside the user's plan

[#8214](https://github.com/macro-inc/macro/pull/8214), merged 2026-10-20.

## Symptom

Home recommendations returned 403 for free users, and Try again repeated the same failure.

## Root cause

`createHomeRecommendations.ts` hardcoded a model that the backend no longer allowed on the free plan.

## Fix

The frontend uses model helpers derived from the backend's free tier. Home suggestions only show retry for retryable errors, and routines use the model appropriate to the user's plan.

## How it was found

Production request traces showed repeated 403 responses from the recommendation flow.

## Prevention

`.agents/rules/web/data.md` requires plan-aware model selection. `apps/web/src/lib/queries/ai/tests/createHomeRecommendations.test.ts` and the Home suggestions test cover the recommendation path.

## Prior art

- [#7621](https://github.com/macro-inc/macro/pull/7621): changed the backend free-tier model restrictions that the frontend had to follow.

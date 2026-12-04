---
pr: 10041
title: "fix(routines): draft in a hidden agent session that checks its routine"
date: 2026-11-08
area: "routines"
crates:
  - "agent_code_mode"
  - "agent_harness"
  - "agent_harness_service"
  - "agent_session"
  - "code-mode-sdk"
  - "macro_db_client"
  - "scheduled_action"
  - "sdk"
  - "trigger_context"
  - "web"
paths:
  - ".sqlx/query-14279722a8fac41955397d73da61e65e292173cd34a8abfa13f37a0ee14a9f25.json"
  - ".sqlx/query-705a5c6a9e49a6b02bf321449d1072f7c807a1a068a6a2ef0017c69ba8ba54b9.json"
  - ".sqlx/query-b4e4d49088030dd2f561225893d1347848fbd939667773fed2d926f0c4d3ab28.json"
  - ".sqlx/query-e8c18ea2ad2a426a433e22f28aff393015b94085e7c4c3b8418a06e365395a8f.json"
  - ".sqlx/query-efa2702d652383441cb05819fb98aef6e83c5b9e40b6ccb0a305baf76ae9a704.json"
  - "Cargo.lock"
  - "apps/web/src/features/routines/core/draft.ts"
  - "apps/web/src/features/routines/draft-storage.test.ts"
  - "apps/web/src/features/routines/draft-storage.ts"
  - "apps/web/src/features/routines/queries/compose-routine.test.ts"
  - "apps/web/src/features/routines/queries/compose-routine.ts"
  - "apps/web/src/features/routines/queries/compose-step.test.ts"
  - "apps/web/src/features/routines/routine-created-item.tsx"
  - "apps/web/src/features/routines/routine-new.tsx"
  - "apps/web/src/features/routines/views/routine-new.tsx"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/triggerOriginOneOfNine.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "apps/web/src/lib/service-clients/service-scheduled-action/client.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/checkRoutineRequest.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/checkedStepProblems.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/createdItem.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/createdItemEntityType.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/draftContext.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/draftCreated.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/draftCreatedEntityType.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/draftOneOfSeven.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/draftedRoutine.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/draftedStep.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/namedItem.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/routineCheck.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/workspace.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/workspaceAgent.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/workspaceTag.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/openapi.json"
  - "crates/agent_code_mode/src/domain/documentation/test.rs"
  - "crates/agent_harness/src/domain/service/lifecycle_events.rs"
  - "crates/agent_harness/src/domain/service/test/warm.rs"
  - "crates/agent_harness/src/domain/service/warm.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/routines.rs"
  - "crates/agent_session/src/domain/routines/models.rs"
  - "crates/agent_session/src/domain/routines/service.rs"
  - "crates/agent_session/src/domain/routines/service/test.rs"
  - "crates/agent_session/src/inbound/routine_sessions.rs"
  - "crates/agent_session/src/inbound/routine_sessions/test.rs"
  - "crates/agent_session/src/testing.rs"
  - "crates/macro_db_client/migrations/20261107024822_scheduled_action_draft.sql"
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/Cargo.toml"
  - "crates/scheduled_action/src/domain/drafts.rs"
  - "crates/scheduled_action/src/domain/drafts/test.rs"
  - "crates/scheduled_action/src/domain/models.rs"
  - "crates/scheduled_action/src/domain/ports.rs"
  - "crates/scheduled_action/src/domain/service.rs"
  - "crates/scheduled_action/src/domain/service/test.rs"
  - "crates/scheduled_action/src/domain/service/test/check.rs"
  - "crates/scheduled_action/src/inbound/axum_router.rs"
  - "crates/scheduled_action/src/inbound/draft_router/test.rs"
  - "crates/scheduled_action/src/outbound.rs"
  - "crates/scheduled_action/src/outbound/agent_session_client.rs"
  - "crates/scheduled_action/src/outbound/pg_draft_hand_backs.rs"
  - "crates/scheduled_action/src/outbound/pg_draft_hand_backs/test.rs"
  - "crates/scheduled_action/src/swagger.rs"
  - "crates/trigger_context/src/origin.rs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/navigation.md"
  - "packages/code-mode-sdk/scripts/generate.ts"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/generated/scheduled-action/index.ts"
  - "packages/sdk/generated/scheduled-action/sdk.gen.ts"
  - "packages/sdk/generated/scheduled-action/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "packages/sdk/specs/scheduled-action.json"
  - "packages/sdk/src/entities/agent-sessions/origin.ts"
  - "packages/sdk/src/entities/databases/database.ts"
  - "packages/sdk/src/entities/initiatives/initiative.ts"
  - "packages/sdk/src/entities/routines/namespace.ts"
  - "packages/sdk/src/entities/routines/routine.ts"
  - "packages/sdk/src/macro.ts"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/main.rs"
  - "services/agent_harness_service/src/routine_drafts.rs"
  - "services/agent_harness_service/src/scheduling.rs"
severity: user-facing
source: enriched
---

# fix(routines): draft in a hidden agent session that checks its routine

[#10041](https://github.com/macro-inc/macro/pull/10041), merged 2026-11-08.

## Symptom

Draft it could fail with HTTP 413 in large workspaces. Drafts with smaller requests could still miss named entities.

## Root cause

The old composer sent the whole workspace with each request, while the drafter passed only a limited initial slice of each entity type to the model.

## Fix

The drafting route runs an unlisted agent session that can resolve named items with workspace tools and validate the proposed routine. The web routines flow stores the created-item details and shows them alongside the draft.

## How it was found

The oversized draft requests hit Axum's body limit.

## Prevention

`scheduled_action/src/domain/drafts/test.rs` and `scheduled_action/src/inbound/draft_router/test.rs` cover the draft flow. `features/routines/draft-storage.test.ts` and `queries/compose-routine.test.ts` cover the web contract.

## Prior art

- [#10074](https://github.com/macro-inc/macro/pull/10074): Hotfix that stopped including the full workspace in draft requests.

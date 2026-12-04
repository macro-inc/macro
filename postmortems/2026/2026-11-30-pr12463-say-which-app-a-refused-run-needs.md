---
pr: 12463
title: "fix(routines): say which app a refused run needs"
date: 2026-11-30
area: "routines"
crates:
  - "routines"
  - "scheduled_action"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/agent-cards/components/cards.test.tsx"
  - "apps/web/src/features/agent-cards/components/routine-card.tsx"
  - "apps/web/src/features/routines/queries/run-refusal.test.ts"
  - "apps/web/src/features/routines/queries/run-refusal.ts"
  - "apps/web/src/features/routines/queries/schedules.test.tsx"
  - "apps/web/src/features/routines/queries/schedules.ts"
  - "apps/web/src/features/routines/routine-detail.tsx"
  - "apps/web/src/features/routines/routine-row-menu-actions.ts"
  - "apps/web/src/lib/i18n/locales/en/routine-menu.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/client.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/routineAppsCode.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/routineAppsErrorBody.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/openapi.json"
  - "apps/web/src/lib/service-clients/service-scheduled-action/routine-apps.ts"
  - "crates/routines/AGENTS.md"
  - "crates/routines/src/outbound.rs"
  - "crates/routines/src/outbound/test.rs"
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/src/domain/execution.rs"
  - "crates/scheduled_action/src/domain/execution/test.rs"
  - "crates/scheduled_action/src/domain/models.rs"
  - "crates/scheduled_action/src/domain/models/test.rs"
  - "crates/scheduled_action/src/domain/target_runner.rs"
  - "crates/scheduled_action/src/domain/target_runner/test.rs"
  - "crates/scheduled_action/src/inbound/axum_router.rs"
  - "crates/scheduled_action/src/inbound/axum_router/app_refusal.rs"
  - "crates/scheduled_action/src/inbound/axum_router/test.rs"
  - "crates/scheduled_action/src/outbound/pg_polling_dispatcher.rs"
  - "crates/scheduled_action/src/outbound/tokio_dispatcher.rs"
  - "crates/scheduled_action/src/swagger.rs"
  - "docs/agent-guide/navigation.md"
  - "packages/sdk/generated/scheduled-action/index.ts"
  - "packages/sdk/generated/scheduled-action/types.gen.ts"
  - "packages/sdk/specs/scheduled-action.json"
severity: user-facing
source: enriched
---

# fix(routines): say which app a refused run needs

[#12463](https://github.com/macro-inc/macro/pull/12463), merged 2026-11-30.

## Symptom

Run now could show only an HTTP 422 for a routine app refusal, while history did not name the required apps or explain why the agent could not use them.

## Root cause

The client did not read the plain-text error and the runner recorded a generic missing-app message.

## Fix

Carry named apps and refusal reasons through `RoutineAppsError`. Use the structured error for run history and the shared frontend `runRefusalMessage` for the toast.

## How it was found

_not recorded_

## Prevention

Added refusal handling coverage in `routines/queries/run-refusal.test.ts` and `scheduled_action/src/domain/target_runner/test.rs`.

## Prior art

None found.

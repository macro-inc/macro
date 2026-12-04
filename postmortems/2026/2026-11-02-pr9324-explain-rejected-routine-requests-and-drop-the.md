---
pr: 9324
title: "fix(routines)!: explain rejected routine requests and drop the cron-only body"
date: 2026-11-02
area: "routines"
crates:
  - "agent_code_mode"
  - "code_execution"
  - "scheduled_action"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - "apps/web/src/features/routines/primitives/template-activation.ts"
  - "apps/web/src/features/routines/queries/routine-draft.ts"
  - "apps/web/src/features/routines/queries/schedules.ts"
  - "apps/web/src/features/routines/queries/templates.ts"
  - "apps/web/src/features/routines/routine-creator.test.tsx"
  - "apps/web/src/lib/service-clients/service-scheduled-action/client.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/actionConfiguration.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/actionConfigurationUpdate.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/createScheduledAction.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/legacyActionConfiguration.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/legacyActionConfigurationTask.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/updateScheduledAction.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/openapi.json"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/src/domain/models.rs"
  - "crates/scheduled_action/src/domain/models/test.rs"
  - "crates/scheduled_action/src/domain/ports.rs"
  - "crates/scheduled_action/src/domain/service.rs"
  - "crates/scheduled_action/src/domain/service/test.rs"
  - "crates/scheduled_action/src/domain/service/test/admission.rs"
  - "crates/scheduled_action/src/domain/templates.rs"
  - "crates/scheduled_action/src/domain/templates/test.rs"
  - "crates/scheduled_action/src/inbound/axum_router.rs"
  - "crates/scheduled_action/src/inbound/axum_router/test.rs"
  - "crates/scheduled_action/src/inbound/axum_router/test/owned_purge.rs"
  - "crates/scheduled_action/src/inbound/template_router.rs"
  - "crates/scheduled_action/src/swagger.rs"
  - "crates/scheduled_action/tests/event_routines.rs"
  - "packages/sdk-docs/reference/generated/scheduled-action/types.gen/README.md"
  - "packages/sdk-docs/reference/generated/scheduled-action/types.gen/type-aliases/ActionConfiguration.md"
  - "packages/sdk-docs/reference/generated/scheduled-action/types.gen/type-aliases/ActionConfigurationUpdate.md"
  - "packages/sdk-docs/reference/generated/scheduled-action/types.gen/type-aliases/ActivateScheduledActionTemplateData.md"
  - "packages/sdk-docs/reference/generated/scheduled-action/types.gen/type-aliases/CreateScheduledAction.md"
  - "packages/sdk-docs/reference/generated/scheduled-action/types.gen/type-aliases/CreateScheduledActionData.md"
  - "packages/sdk-docs/reference/generated/scheduled-action/types.gen/type-aliases/LegacyActionConfiguration.md"
  - "packages/sdk-docs/reference/generated/scheduled-action/types.gen/type-aliases/UpdateScheduledAction.md"
  - "packages/sdk-docs/reference/generated/scheduled-action/types.gen/type-aliases/UpdateScheduledActionData.md"
  - "packages/sdk-docs/reference/src/entities/routines/namespace/classes/RoutineNamespace.md"
  - "packages/sdk-docs/reference/src/entities/routines/routine/interfaces/RoutineOptions.md"
  - "packages/sdk-docs/reference/src/utils/unwrap/classes/MacroApiError.md"
  - "packages/sdk/generated/scheduled-action/index.ts"
  - "packages/sdk/generated/scheduled-action/types.gen.ts"
  - "packages/sdk/specs/scheduled-action.json"
  - "packages/sdk/src/entities/routines/namespace.ts"
  - "packages/sdk/src/entities/routines/routine.ts"
  - "packages/sdk/src/utils/unwrap.ts"
  - "packages/sdk/tests/routines.test.ts"
severity: user-facing
source: enriched
---

# fix(routines)!: explain rejected routine requests and drop the cron-only body

[#9324](https://github.com/macro-inc/macro/pull/9324), merged 2026-11-02.

## Symptom

A rejected routine creation in code mode showed only the HTTP 400 status.

## Root cause

The untagged legacy/current body decoder hid which field failed, and `MacroApiError` omitted server validation details from its message.

## Fix

Scheduled action handlers use `ActionConfiguration` and `ActionConfigurationUpdate` and remove the legacy cron-only body. The SDK includes the server's validation text and documents the cron and model-or-agent requirements.

## How it was found

_not recorded_

## Prevention

`crates/scheduled_action/src/inbound/axum_router/test.rs` covers request validation. `packages/sdk/tests/routines.test.ts` covers the SDK error and request shape.

## Prior art

None found.

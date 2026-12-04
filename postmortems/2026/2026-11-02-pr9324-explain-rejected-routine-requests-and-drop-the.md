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
source: backfilled
---

# fix(routines)!: explain rejected routine requests and drop the cron-only body

[#9324](https://github.com/macro-inc/macro/pull/9324), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

`macro.routines.create(...)` failed in code mode with only `MacroApiError: Macro API error 400`, so agents could not tell what the server rejected.

There were two separate causes, and the error path hid both:

- **Five-field cron.** The scheduler takes 6- or 7-field cron (`sec min hour dom mon dow [year]`). Because the create body was an untagged serde enum of the current shape and an old cron-only shape, every bad field came back as "did not match any variant", and the router then replaced that text with `invalid scheduled action request`.
- **No `model` or `agent`.** Both are optional in `RoutineOptions`, but the server needs at least one. The server already returned a clear message (`invalid routine task; select a model or agent and provide instructions`), but `MacroApiError` kept the body in `data` and left it out of `message`. Code mode prints only `String(error)`, so the agent never saw it.

MACRO-4521

## Fix

- **scheduled_action (breaking):** removes the cron-only request body (a top-level `schedule` and `timezone` with no `trigger`). Create and update now take `ActionConfiguration` and `ActionConfigurationUpdate` directly, both deriving `Deserialize` with `deny_unknown_fields`, so serde names the failing field. The router returns that rejection text instead of `invalid scheduled action request`. Every sender (web, SDK, the `routines` tool client) already sends `trigger`; only test fixtures used the old body. A schedule with the wrong number of fields gets an explanation and a working example:
  ```
  cron schedule `*/10 * * * *` has 5 fields; use 6 or 7 (second minute hour day-of-month month day-of-week [year]), e.g. `0 */10 * * * *` for every ten minutes
  ```
- **Generated clients:** the OpenAPI request schemas are now `ActionConfiguration` and `ActionConfigurationUpdate`, replacing `CreateScheduledAction`, `UpdateScheduledAction` and `LegacyActionConfiguration`. The web client, SDK types and SDK reference are regenerated, and web imports are renamed.
- **SDK:** `MacroApiError.message` now includes the server's text, `message` or `error` (up to 500 characters), e.g. `Macro API error 400: invalid routine task; …`. `data` still holds the parsed body.
- **Docs:** `routines.create` documents that `model` or `agent` is required and describes the cron format. It has recurring and one-off examples, both created and deleted against the live API. The code-mode bundle, agent docs and SDK reference are regenerated.

The run-once trigger is being built separately and is out of scope here.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/routine-creator.test.tsx`
- `crates/scheduled_action/tests/event_routines.rs`
- `packages/sdk/tests/routines.test.ts`

## Prior art

_not recorded_

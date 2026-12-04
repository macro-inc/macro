---
pr: 9141
title: "fix(routines): gate template sharing with PostHog"
date: 2026-10-29
area: "routines"
crates:
  - "agent_code_mode"
  - "agent_harness_service"
  - "scheduled_action"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Message/MentionedRoutineTemplates.tsx"
  - "apps/web/src/features/routines/routine-detail.test.tsx"
  - "apps/web/src/features/routines/routine-detail.tsx"
  - "apps/web/src/features/routines/routine-template.tsx"
  - "apps/web/src/features/routines/views/routine-detail.tsx"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/routineTemplate.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/openapi.json"
  - "apps/web/src/vite-env.d.ts"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/Cargo.toml"
  - "crates/scheduled_action/src/domain/ports.rs"
  - "crates/scheduled_action/src/domain/service/test.rs"
  - "crates/scheduled_action/src/domain/templates.rs"
  - "crates/scheduled_action/src/domain/templates/test.rs"
  - "crates/scheduled_action/src/inbound/template_router.rs"
  - "docs/agent-guide/navigation.md"
  - "packages/sdk-docs/reference/generated/scheduled-action/types.gen/type-aliases/RoutineTemplate.md"
  - "packages/sdk/README.md"
  - "packages/sdk/generated/scheduled-action/types.gen.ts"
  - "packages/sdk/specs/scheduled-action.json"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/scheduling.rs"
severity: user-facing
source: backfilled
---

# fix(routines): gate template sharing with PostHog

[#9141](https://github.com/macro-inc/macro/pull/9141), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Routine templates need a controlled rollout before general availability. Existing links and API callers must obey the same rollout as the UI.

## Fix

- Gate sharing actions, template pages, activation dialogs, message cards, and source-template links behind `enable-routine-sharing`.
- Enforce the same per-user flag in the template domain service for publishing, reading, and activation. Missing configuration, disabled flags, and evaluation failures return 404.
- Preserve ordinary routines, already activated copies, and the owner-only unshare API.
- Add regression coverage and document rollout behavior. Enable the PostHog flag for both client and server evaluation when allowing selected users access.

The feature defaults off when deployed. No live PostHog configuration or production data is changed by this PR.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/routine-detail.test.tsx`

## Prior art

_not recorded_

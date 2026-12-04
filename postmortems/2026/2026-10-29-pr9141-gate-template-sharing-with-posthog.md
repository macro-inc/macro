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
source: enriched
---

# fix(routines): gate template sharing with PostHog

[#9141](https://github.com/macro-inc/macro/pull/9141), merged 2026-10-29.

## Symptom

Routine template links and API calls could expose the feature outside a controlled
rollout.

## Root cause

The frontend entry points and template domain operations had no shared per-user flag
gate.

## Fix

`apps/web/src/lib/core/constant/featureFlags.ts` defines `enable-routine-sharing` and
the routine screens and message cards honor it. The scheduled-action template service
requires the same flag for publishing, reading, and activation. An unavailable
evaluation returns HTTP 404.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/routines/routine-detail.test.tsx` and
`crates/scheduled_action/src/domain/templates/test.rs` add coverage for the sharing
gate.

## Prior art

None found.

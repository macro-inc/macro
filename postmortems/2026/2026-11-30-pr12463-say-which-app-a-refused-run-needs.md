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
source: backfilled
---

# fix(routines): say which app a refused run needs

[#12463](https://github.com/macro-inc/macro/pull/12463), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

When the server refuses to start a routine run over the routine's apps, the
person learns nothing they can act on. Pressing **Run now** showed a toast
reading "HTTP error! status: 422", because the 422 body was plain text the
web client never read. The run's history said "connect every app this
routine requires", without naming an app, and gave no hint when the real
problem was that the routine's agent can't use apps at all.

## Fix

The session's check already knows which of the two refusals it is, and the
routine's task lists its apps. The runner now turns the refusal into an
error that carries the app names, and every place that reports the run reads
the names from it:

```
agent_session check ── AppNotConnected | AppsUnsupported
        │
TargetRunner ── RoutineAppsError::{NotConnected, Unsupported}(app names, each once)
        │
        ├─ run history error  ← its Display:
        │    "This routine needs GitHub connected. Connect it under
        │     Connections on the routine's page, then run it again."
        ├─ finished-run notification ← apps_to_connect (NotConnected only)
        ├─ dispatcher logs ← refusal kind and app count, no names
        └─ POST /scheduled-actions/{id}/execute
             422 RoutineAppsErrorBody { error, code, apps }
                 │
                 ├─ web runNow ── ROUTINE_APPS error ── toast text from i18n
                 └─ RunRoutine tool ── "Routine not run: <error> …"
```

The message points at the routine's own **Connections** section rather than
Settings → Integrations, because Integrations doesn't list every app a
routine can require (Google Sheets, for one), while each row under
Connections has its own **Connect** button.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-cards/components/cards.test.tsx`
- `apps/web/src/features/routines/queries/run-refusal.test.ts`
- `apps/web/src/features/routines/queries/schedules.test.tsx`

## Prior art

_not recorded_

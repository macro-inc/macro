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
source: backfilled
---

# fix(routines): draft in a hidden agent session that checks its routine

[#10041](https://github.com/macro-inc/macro/pull/10041), merged 2026-11-08.

## Symptom

_not recorded_

## Root cause

**Draft it** on a new routine failed for people with large workspaces with
"Couldn’t draft that routine. Please try again." The web composer posted the
person's whole workspace (labels, tags, channels, projects, people, agents)
with each draft, and the draft route refused bodies over axum's 2 MB limit
with 413. When the body did fit, the drafter showed the model only the first
60 items of each kind, so the channel a description named could be missing.
A minimal hotfix already stopped the web from sending the workspace (#10074);
this replaces how the drafter finds what the words name.

## Fix

The draft runs in an ordinary hidden agent session of the in-process Macro
agent, as the person, with its usual tools, on the model their Ask AI steps
use (the web sends the plan's default, so the free plan drafts on the free
model). It is the person's own session (source `user`, origin `requested`),
hidden: a background session that notifies nobody and isn't a routine's run.

The rules for writing a routine live in one place, the SDK's routines guide
(`@agent` on `RoutineNamespace`), which every code-mode session reads when it
sets up a routine in chat. It covers the following:

1. find each item the request names with SDK search, paging and refining
   until it finds the item whose name is exactly the one used, never one
   that only contains it;
2. watch items through the event filter's `entities` handles, never ids;
3. create only what the routine needs to exist before it runs and uses by id
   (a database "a new database called Bug log" asks for), nothing else;
4. never do the routine's own work while setting it up ("every Monday make a
   task" makes no task today);
5. name cron weekdays (`MON`), since weekday numbers start at 1 = Sunday;
6. check with `macro.routines.check` before creating.

The drafter's prompt (the brief) embeds that same guide and adds only what is
particular to drafting. The session can't ask the person, so it leaves out a
name that matches nothing or several items, and the review shows the usual
picker. It hands the routine back by checking it with `macro.routines.check`,
which runs saving's checks and saves nothing, naming what it created, until
the check passes.

```
drafts route (replica A)              session turn (any replica)
  begin draft row (session id)
  prepare + prompt hidden session ──►  search, create setup items, write
                                       routine, macro.routines.check(...)
                                          │  POST /scheduled-actions/check
                                          ▼  (replica B)
                                       code-mode invocation → session id
                                       → keep check + created on the row
  read turn status until it ends  ◄──  turn ends
  (or 15 s after a passing check)
  stop session, wait 2 s, read its agent activity (Created rows)

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/10041)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/draft-storage.test.ts`
- `apps/web/src/features/routines/queries/compose-routine.test.ts`
- `apps/web/src/features/routines/queries/compose-step.test.ts`

## Prior art

_not recorded_

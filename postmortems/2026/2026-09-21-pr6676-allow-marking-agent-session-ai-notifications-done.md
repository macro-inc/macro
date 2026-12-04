---
pr: 6676
title: "fix(inbox): allow marking agent-session (AI) notifications done"
date: 2026-09-21
area: "inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/lib/queries/notification/entity-mutations.ts"
  - "apps/web/src/lib/queries/notification/tests/entity-mutations.test.ts"
  - "apps/web/src/lib/queries/notification/tests/user-notifications.test.tsx"
  - "apps/web/src/lib/queries/notification/user-notifications.ts"
severity: user-facing
source: backfilled
---

# fix(inbox): allow marking agent-session (AI) notifications done

[#6676](https://github.com/macro-inc/macro/pull/6676), merged 2026-09-21.

## Symptom

AI agent notifications (`agent_session_settled`, `agent_session_waiting_for_input`, `agent_session_mentioned`) could not be marked done from the inbox. Reported by Teo in #bug-reports.

## Root cause

Agent-session notifications render in the inbox as `agent_session` rows, but that entity type was never added to the frontend mark-done plumbing when the notifications shipped in #6343:

- `makeMarkDoneAction.canExecute` did not allow `agent_session`, so the Mark Done action, `e` hotkey, and context-menu item never attached to those rows.
- `toNotificationEntityRef` / `ENTITY_TYPE_TO_GRAPHQL` had no `agent_session` → `AGENT_SESSION` mapping, so with `enable-graphql-soup` on, the entity-scoped `updateNotificationsForEntity` write had no target (empty entity list and empty id list).

The backend already accepts `AGENT_SESSION` in `updateNotificationsForEntity` and the ID-based bulk-done path is kind-agnostic, so no Rust changes are needed.

## Fix

- `make-mark-done-action.ts`: allow `agent_session` in `canExecute`.
- `entity-mutations.ts`: add `agent_session` to the entity ref union, switch, and GraphQL enum map.
- `user-notifications.ts`: map `agent_session` notifications to the `agentSession` soup tag so an incoming agent notification bumps the row and restores it to done-filtered inbox feeds after it was marked done (arrival-side counterpart of the fix).
- Tests for each of the above.

## How it was found

_not recorded_

## Prevention

- `vitest`: 71 tests pass across `make-mark-done-action.test.ts`, `utils.test.ts`, `entity-mutations.test.ts`, `user-notifications.test.tsx` (including 4 new agent-session cases).
- `just check` and `bun type-check` pass.
- Local stack: seeded an `agent_session` + `agent_session_settled` notification, then
  - marked it done from the inbox via context menu (ID path, flag off): row removed, stays gone after reload, `user_notification.state = done` in Postgres.
  - ran `updateNotificationsForEntity` with `entityType: AGENT_SESSION` / `MARK_DONE` against the local DSS GraphQL endpoint (entity path, flag on): returns the notification as `DONE`, confirmed in Postgres.

[agent-notification-mark-done-id-path.mp4](https://cursor.com/agents/bc-c8236726-e63e-4197-8643-c23073805b12/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fagent-notification-mark-done-id-path.mp4)

[GraphQL updateNotificationsForEntity with AGENT_SESSION returns DONE](https://cursor.com/agents/bc-c8236726-e63e-4197-8643-c23073805b12/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fgraphql-agent-session-mark-done-mutation.webp)

## Prior art

_not recorded_

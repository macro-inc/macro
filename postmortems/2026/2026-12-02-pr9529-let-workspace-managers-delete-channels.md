---
pr: 9529
title: "fix(channels): let workspace managers delete channels"
date: 2026-12-02
area: "channels"
crates:
  - "channels"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/make-delete-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/actions/use-block-entity-commands.ts"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.test.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "apps/web/src/lib/queries/team/admin-of-teammate.test.tsx"
  - "apps/web/src/lib/queries/team/teams.ts"
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/domain/entity_mutation.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
  - "crates/channels/src/domain/service/test/deletion.rs"
  - "docs/agent-guide/channels.md"
  - "packages/sdk/src/entities/channels/channel.ts"
severity: user-facing
source: backfilled
---

# fix(channels): let workspace managers delete channels

[#9529](https://github.com/macro-inc/macro/pull/9529), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

A workspace admin could not delete a private or public channel created by someone else on their team. Main already lets the channel owner delete any channel, and a team admin delete a team channel of that team.

## Fix

- Enforce workspace-admin channel deletion in `ChannelServiceImpl::delete_channel` (`crates/channels/src/domain/service.rs`) using existing repository ports (`get_channel_info`, `is_direct_agent_conversation`, `get_user_team_id`, `user_is_team_admin`):
  - The active channel owner (`ParticipantRole::Owner`) can delete any channel, including direct messages.
  - A team owner or admin can delete a `team` channel of that team.
  - A team owner or admin can also delete a `private` or `public` channel they actively participate in whose active owner belongs to that team.
  - Direct messages and direct agent conversations stay with the channel owner.
- Gate channel deletion in the web app (`apps/web/src/features/next-soup/actions/make-delete-action.ts`, `apps/web/src/lib/queries/team/teams.ts`):
  - Keep `teamId` required for `team` channels.
  - Add `useIsAdminOfTeammate` and require active participation plus teammate ownership for `private` and `public` channels so admins are not shown Delete on external channels.
- Update channel deletion docs (`crates/channels/AGENTS.md`, `docs/agent-guide/channels.md`, `packages/sdk/src/entities/channels/channel.ts`) and add backend and frontend unit tests.

Macro agent session: https://macro.com/app/agent/01a1a746-ef07-7779-a377-b20acefbb2d9

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/actions/make-delete-action.test.ts`
- `apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.test.ts`
- `apps/web/src/features/soup/createSoupEntityActions.test.ts`
- `apps/web/src/lib/queries/team/admin-of-teammate.test.tsx`

## Prior art

_not recorded_

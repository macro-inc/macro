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
source: enriched
---

# fix(channels): let workspace managers delete channels

[#9529](https://github.com/macro-inc/macro/pull/9529), merged 2026-12-02.

## Symptom

A workspace admin who participated in a private or public channel could not delete it when another teammate owned it.

## Root cause

The team-admin deletion path applied to team channels only.

## Fix

`ChannelServiceImpl::delete_channel` permits an admin to delete a private or public channel when they actively participate and the active owner is on their team. The frontend mirrors those prerequisites when exposing Delete.

## How it was found

_not recorded_

## Prevention

`crates/channels/src/domain/service/test/deletion.rs`, `apps/web/src/features/next-soup/actions/make-delete-action.test.ts`, and `apps/web/src/lib/queries/team/admin-of-teammate.test.tsx` cover the scope of the permission.

## Prior art

None found.

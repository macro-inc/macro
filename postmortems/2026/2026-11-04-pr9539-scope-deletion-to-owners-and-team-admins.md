---
pr: 9539
title: "fix(channels): scope deletion to owners and team admins"
date: 2026-11-04
area: "channels"
crates:
  - "agent_harness"
  - "channels"
  - "web"
paths:
  - ".sqlx/query-4d8a57cf1b7120220ee124a5cefaa758ffd5f337e27cca9431d00537e8e81c6a.json"
  - ".sqlx/query-c45d3a5053e31c82cb7484c9490d939efa1a1068f2ba2fd54b4486d6ea43bd24.json"
  - ".sqlx/query-f04a97eb13684a35daf6c5ff52890da499864d7f8e97a390a11b384d6429fa13.json"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/entity/queries/bulk-delete-result.ts"
  - "apps/web/src/features/entity/queries/dss.test.tsx"
  - "apps/web/src/features/entity/queries/dss.ts"
  - "apps/web/src/features/entity/utils/buildEntityData.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/actions/use-block-entity-commands.ts"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.test.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "apps/web/src/lib/queries/soup/search.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "apps/web/src/lib/queries/team/teams.ts"
  - "crates/agent_harness/src/domain/service/test/chat_reply/conversations.rs"
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/domain/entity_mutation.rs"
  - "crates/channels/src/domain/ports.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
  - "crates/channels/src/domain/service/test/deletion.rs"
  - "crates/channels/src/inbound/axum_router.rs"
  - "crates/channels/src/outbound/pg_channels_repo.rs"
  - "crates/channels/src/outbound/pg_channels_repo/tests.rs"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): scope deletion to owners and team admins

[#9539](https://github.com/macro-inc/macro/pull/9539), merged 2026-11-04.

## Symptom

Team administrators needed to delete channels for their own team while keeping other channels outside that authority.

## Root cause

The deletion paths did not share an authorization rule that checked both team channel type and the actor's role in that exact team.

## Fix

The channel domain permits deletion by the owner or by an admin or owner of the exact team for a team channel. REST and permanent entity deletion share the check, and the frontend restores the supported actions and preserves partial successes.

## How it was found

_not recorded_

## Prevention

`channels/src/domain/service/test/deletion.rs` covers owner and exact-team authorization. `dss.test.tsx` and `make-delete-action.test.ts` cover bulk outcomes and retry.

## Prior art

- [#9529](https://github.com/macro-inc/macro/pull/9529): Added channel deletion for workspace managers before this scope correction.

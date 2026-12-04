---
pr: 7518
title: "fix(channels): restore channel picture actions and let any participant set them"
date: 2026-10-16
area: "channels"
crates:
  - "channels"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/channel-picture.ts"
  - "apps/web/src/features/entity/types/entity.ts"
  - "apps/web/src/features/next-soup/actions/index.ts"
  - "apps/web/src/features/next-soup/actions/make-channel-picture-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-channel-picture-action.ts"
  - "apps/web/src/features/next-soup/actions/make-rename-action.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "apps/web/src/lib/queries/channel/picture.ts"
  - "apps/web/src/lib/queries/channel/tests/picture.test.tsx"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/channels/src/domain/ports.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
  - "crates/channels/src/inbound/axum_router/profile_picture.rs"
  - "crates/channels/src/inbound/axum_router/test.rs"
  - "crates/channels/src/inbound/toolset/test.rs"
  - "docs/agent-guide/channels.md"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(channels): restore channel picture actions and let any participant set them

[#7518](https://github.com/macro-inc/macro/pull/7518), merged 2026-10-16.

## Symptom

Channel picture actions were missing from the channels rail and Chat detail menus, and regular participants could not change the picture.

## Root cause

The actions only existed in `NewChannelBlockAdapter` and had no shared soup action registration. Frontend and endpoint authorization checked for an administrator.

## Fix

Register channel picture actions with the shared entity action builder and reuse `canEditChannelIdentity`. Use a `MemberParticipantRole` access receipt on the picture endpoint.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6502](https://github.com/macro-inc/macro/pull/6502): added channel profile pictures to the split menu.
- [#6596](https://github.com/macro-inc/macro/pull/6596): broadened the channel rename eligibility used as the model for picture changes.

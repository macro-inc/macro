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
source: backfilled
---

# fix(channels): restore channel picture actions and let any participant set them

[#7518](https://github.com/macro-inc/macro/pull/7518), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Backend:** the picture endpoint now takes `EntityAccessReceipt<MemberParticipantRole>`, matching what renaming already requires. The DM rejection, caller-owns-the-file check, upload-completion check, and format check are unchanged. Regenerated the affected OpenAPI/SDK summaries.
- **Frontend:** new `makeChannelPictureAction` registered in `createSoupEntityActions`, so `Set channel picture` / `Remove channel picture` now sit beside `Rename` in the rail context menu, the Chat header ellipsis menu, and the mobile action drawer. `Remove` only appears when the channel has a picture.
- **One permission rule:** `canEditChannelIdentity` (non-DM + active participant) now backs rename, the new entity action, and the block title menu, which previously had its own admin/owner check.
- `useChannelPictureActions` was split into a channel-agnostic `useChannelPictureEditor` plus the existing channel-bound wrapper, so the menus share one implementation of the validation and toasts.
- `createCachedChannelPicture` replaces a bare `getQueryData` read: it subscribes to the channel-picture scope of the query cache and tracks each read, so a menu built against a cold cache gains `Remove channel picture` once the avatar's query lands instead of staying stale until reopened.
- Updated `docs/AGENT_GUIDE/channels.md`, which previously documented both the admin-only rule and the menu's absence. Also dropped `Remind me` from the channel menu list there, since #7536 narrowed reminders to email.

## How it was found

_not recorded_

## Prevention

`cargo test -p channels --all-features`: 282 passed, including a rewritten service test that now covers member/admin/owner, a new test that a channel-view-only receipt is still refused, and a router test that a non-participant gets 401.

Frontend: 761 tests pass across the touched areas, including `make-channel-picture-action.test.ts` and two new cases for the cache reader — one that a gated "remove" recomputes when the picture arrives (verified to fail without the subscription) and one that the subscription is torn down with its owner. `just check` and `tsc --noEmit` are clean.

API-level permission check on the local stack, as a plain `member` of a private channel:

```
Channel 'Perms Check' participants:
  macro|member-test@macro.com        role=member
  macro|picture-test@macro.com       role=owner

PUT /channels/{id}/profile_picture
  member-test@macro.com (role=member) set picture    -> 204 No Content
  member-test@macro.com (role=member) remove picture -> 204 No Content
  outsider-test@macro.com (not a participant)        -> 401 Unauthorized
```

Browser walkthrough signed in as that plain member. Rail context menu, with the channel's picture already set:

[Channels rail context menu listing Rename, Set channel picture and Remove channel picture](https://cursor.com/agents/bc-019fab68-4520-4be4-8a63-5f276e8ffded/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmember-rail-menu-both-items.webp)

Chat detail header ellipsis menu, same items:

[Channel header ellipsis menu listing Set channel picture and Remove channel picture](https://cursor.com/agents/bc-019fab68-4520-4be4-8a63-5f276e8ffded/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmember-header-menu.webp)

After `Remove channel picture`, the icon reverts to the default hash and the menu drops the remove entry:

[Rail context menu after removal, offering Set channel picture but not Remove](https://cursor.com/agents/bc-019fab68-4520-4be4-8a63-5f276e8ffded/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmember-menu-no-remove.webp)

The member then set it again from the rail menu, and the write landed server-side (`profile_picture_id` populated in the channel preview):

[Channel rail row and header showing the uploaded picture](https://cursor.com/agents/bc-019fab68-4520-4be4-8a63-5f276e8ffded/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmember-picture-set-again.webp)

## Prior art

_not recorded_

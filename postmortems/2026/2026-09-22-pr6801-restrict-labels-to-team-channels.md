---
pr: 6801
title: "fix(channels): restrict labels to team channels"
date: 2026-09-22
area: "channels"
crates:
  - "channel_labels"
  - "web"
paths:
  - ".sqlx/query-0935d6e6df07b7a7b05f9d284dc5c780ece714f7357c7e5d8430b298f7fd2ed8.json"
  - ".sqlx/query-0f6fb3b1db8347505a6104b4dcf3a9a1f918cc66344494c95e3bacffcdb418ad.json"
  - ".sqlx/query-158f9b090edb519c7f9bcb11b4053878870558208d979eb90cde3d9b2c3b0c0a.json"
  - ".sqlx/query-21a5251aafa52d9ef1be79a2d66f4cabbc5609b7e5d136489c1a8df3252277b0.json"
  - ".sqlx/query-240725f9f867a15d13b90008e42f8e41f01504c8bbeee1bd1c1b527d2457f8ad.json"
  - ".sqlx/query-26e90b7b244ce94450797f8e0ab9a2fb4ef12d63913566c24238b04fc9b88bff.json"
  - ".sqlx/query-751db03599259334fdab485abcbf6c29da6654f33853b600a208406f2ad17cb0.json"
  - ".sqlx/query-766c7c48742a815496b6d3faa7ed41cfcb8fe63995e99108f08584f60774961b.json"
  - ".sqlx/query-7b26d0501d1026eeeaef076e7a6e9386f2ba163ba045d50954c4fddd397c97e7.json"
  - ".sqlx/query-9114619788863e612cd02ec5d12c6a5c585f731c6d5d6acf1fbc6bccc521d37f.json"
  - ".sqlx/query-f3ee355f36a75fc3cfd40e04a828d57334e6cf21008b7cc26c9e000fff21fc53.json"
  - "apps/web/src/features/channels-view/components/rail/ChannelLabelRows.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelLabelRows.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/SmartTagDialog.tsx"
  - "apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.test.ts"
  - "apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.ts"
  - "apps/web/src/features/channels-view/core/channel-label-eligibility.test.ts"
  - "apps/web/src/features/channels-view/core/channel-label-eligibility.ts"
  - "apps/web/src/features/channels-view/core/smart-tags.test.ts"
  - "apps/web/src/features/channels-view/core/smart-tags.ts"
  - "crates/channel_labels/src/domain/models.rs"
  - "crates/channel_labels/src/domain/models/test.rs"
  - "crates/channel_labels/src/domain/ports.rs"
  - "crates/channel_labels/src/domain/service.rs"
  - "crates/channel_labels/src/domain/service/test.rs"
  - "crates/channel_labels/src/outbound/pg_channel_labels_repo.rs"
  - "crates/channel_labels/src/outbound/pg_channel_labels_repo/test.rs"
  - "crates/channel_labels/src/outbound/pg_channel_labels_repo/test/team_channels.rs"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): restrict labels to team channels

[#6801](https://github.com/macro-inc/macro/pull/6801), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Restrict manual and smart labels to team channels using the existing channel type and team ID. Shared labels also require the channel to belong to the label's team.

Enforce eligibility during atomic creation and assignment, and apply it to label lists, counts, smart matching, and previews. Public/private channels and DMs retain normal navigation, with label menus and drag targets hidden. Previously saved ineligible assignments no longer group channels. Shared smart memberships stay server-authoritative so local name matching cannot add another team's channel.

Team ownership is checked by the backend. Frontend entity rows expose the channel type but not its team ID, so another team's channel may offer a label action that the backend rejects.

Validation:
- 26 Rust tests, including 12 PostgreSQL tests against an isolated migrated local database.
- 42 focused frontend tests, TypeScript checking, and `just check`.
- Chromium verification of actual rail/menu/dialog behavior with mocked backend and outer app capabilities: grouping, normal navigation, menu/drag eligibility, guarded actions, unloaded-member unread actions, and drag registration after type changes and reordering.
- Workspace SQLx metadata regenerated with test queries included.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/components/rail/ChannelLabelRows.test.tsx`
- `apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.test.ts`
- `apps/web/src/features/channels-view/core/channel-label-eligibility.test.ts`
- `apps/web/src/features/channels-view/core/smart-tags.test.ts`

## Prior art

_not recorded_

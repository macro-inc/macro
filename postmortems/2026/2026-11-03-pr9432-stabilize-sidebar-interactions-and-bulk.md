---
pr: 9432
title: "fix(channels): stabilize sidebar interactions and bulk notifications"
date: 2026-11-03
area: "channels"
crates:
  - "agent_code_mode"
  - "code_execution"
  - "notification"
  - "notification_service"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - ".agents/rules/web/libraries.md"
  - ".agents/skills/add-sdk-endpoint/SKILL.md"
  - ".sqlx/query-08b364b38fe87e2ba533537878747ec992207d04198c4e781d7e89bea5b4adce.json"
  - ".sqlx/query-3c051a496c4e59b335d59f4a973ea877e79bd5c956ab8f7dd1dd1809ff6f9766.json"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/drag-drop/create-distance-pointer-sensor.test.ts"
  - "apps/web/src/components/drag-drop/create-distance-pointer-sensor.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailContext.ts"
  - "apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.test.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelSectionNotifications.ts"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelLabelRows.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelRailVirtualizer.test.ts"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelRailVirtualizer.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelSectionDropZone.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelSectionHeading.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ResizableRailSection.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/build-channel-rail-rows.ts"
  - "apps/web/src/features/channels-view/components/rail/next/useSectionReorder.ts"
  - "apps/web/src/features/channels-view/constants.ts"
  - "apps/web/src/features/channels-view/core/smart-tags.test.ts"
  - "apps/web/src/features/channels-view/core/smart-tags.ts"
  - "apps/web/src/features/notifications/SnoozeNotificationsDialog.tsx"
  - "apps/web/src/features/notifications/primitives/create-snooze-controller.ts"
  - "apps/web/src/features/notifications/tests/snooze-controller.test.ts"
  - "apps/web/src/features/settings/SnoozeMobileDialog.test.tsx"
  - "apps/web/src/lib/i18n/locales/en/channel-sections.ts"
  - "apps/web/src/lib/queries/channel-labels/channel-labels.test.tsx"
  - "apps/web/src/lib/queries/channel-labels/channel-labels.ts"
  - "apps/web/src/lib/queries/notification/tests/unsubscribes.test.tsx"
  - "apps/web/src/lib/queries/notification/unsubscribes.ts"
  - "apps/web/src/lib/service-clients/service-notification/client.test.ts"
  - "apps/web/src/lib/service-clients/service-notification/client.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/bulkItem.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/bulkRemoveItemsRequest.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/bulkSetItemsRequest.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/bulkSetItemsRequestSnoozedUntil.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-notification/openapi.json"
  - "crates/agent_code_mode/src/domain/operations.json"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "crates/notification/AGENTS.md"
  - "crates/notification/src/domain/item_preferences.rs"
  - "crates/notification/src/domain/item_preferences/test.rs"
  - "crates/notification/src/inbound/ai_tool/mute_notifications.rs"
  - "crates/notification/src/inbound/ai_tool/mute_notifications/test.rs"
  - "crates/notification/src/outbound/item_preferences.rs"
  - "crates/notification/src/outbound/item_preferences/test.rs"
  - "docs/agent-guide/channels.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/README.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/BulkItem.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/BulkRemoveItemsRequest.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/BulkSetItemsRequest.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/RemoveUnsubscribeItemsData.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/RemoveUnsubscribeItemsError.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/RemoveUnsubscribeItemsErrors.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/RemoveUnsubscribeItemsResponse.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/RemoveUnsubscribeItemsResponses.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/UnsubscribeItemsData.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/UnsubscribeItemsError.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/UnsubscribeItemsErrors.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/UnsubscribeItemsResponse.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/UnsubscribeItemsResponses.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/generated/agent-harness/sdk.gen.ts"
  - "packages/sdk/generated/auth/sdk.gen.ts"
  - "packages/sdk/generated/calendar/sdk.gen.ts"
  - "packages/sdk/generated/cognition/sdk.gen.ts"
  - "packages/sdk/generated/connection/sdk.gen.ts"
  - "packages/sdk/generated/contacts/sdk.gen.ts"
  - "packages/sdk/generated/email/sdk.gen.ts"
  - "packages/sdk/generated/notification/index.ts"
  - "packages/sdk/generated/notification/sdk.gen.ts"
  - "packages/sdk/generated/notification/types.gen.ts"
  - "packages/sdk/generated/properties/sdk.gen.ts"
  - "packages/sdk/generated/scheduled-action/sdk.gen.ts"
  - "packages/sdk/generated/search/sdk.gen.ts"
  - "packages/sdk/generated/static-files/sdk.gen.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/unfurl/sdk.gen.ts"
  - "packages/sdk/package.json"
  - "packages/sdk/scripts/generate.ts"
  - "packages/sdk/specs/notification.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "services/notification_service/AGENTS.md"
  - "services/notification_service/src/api/swagger.rs"
  - "services/notification_service/src/api/unsubscribe.rs"
  - "services/notification_service/src/api/unsubscribe/items.rs"
  - "services/notification_service/src/api/unsubscribe/unsubscribe_item.rs"
severity: user-facing
source: backfilled
---

# fix(channels): stabilize sidebar interactions and bulk notifications

[#9432](https://github.com/macro-inc/macro/pull/9432), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Sidebar refreshes could replace rows during clicks, and long section lists
needed reliable scrolling without rendering every conversation. Section-wide
notification actions also sent a separate request for each channel.

## Fix

Use TanStack Virtual for the redesigned section stack, channel lists, and
search results, with stable row identities and retained drag/focus targets.
An unsized final All channels section shares the outer scroll viewport.
The original sidebar and mobile retain their existing virtualizers.

Section notification actions resolve complete membership, submit atomic item
preference batches, and update the client cache once with confirmed results.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/drag-drop/create-distance-pointer-sensor.test.ts`
- `apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.test.tsx`
- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`
- `apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.test.ts`
- `apps/web/src/features/channels-view/components/rail/next/ChannelRailVirtualizer.test.ts`
- `apps/web/src/features/channels-view/core/smart-tags.test.ts`
- `apps/web/src/features/notifications/tests/snooze-controller.test.ts`
- `apps/web/src/features/settings/SnoozeMobileDialog.test.tsx`
- `apps/web/src/lib/queries/channel-labels/channel-labels.test.tsx`
- `apps/web/src/lib/queries/notification/tests/unsubscribes.test.tsx`
- `apps/web/src/lib/service-clients/service-notification/client.test.ts`

## Prior art

_not recorded_

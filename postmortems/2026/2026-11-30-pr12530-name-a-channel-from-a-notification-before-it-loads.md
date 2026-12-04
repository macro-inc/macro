---
pr: 12530
title: "fix(notifications): name a channel from a notification before it loads"
date: 2026-11-30
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/previewTarget.ts"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/block-channel/component/channel-block-name.test.tsx"
  - "apps/web/src/features/block-channel/component/channel-block-name.ts"
  - "apps/web/src/features/block-channel/utils/link.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications-inbox/open-notification-in-split.test.ts"
  - "apps/web/src/features/notifications-inbox/open-notification-in-split.ts"
  - "apps/web/src/features/notifications-inbox/primitives/row-entity.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-preview-target.test.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-preview-target.ts"
  - "apps/web/src/features/notifications/notification-metadata.ts"
  - "apps/web/src/features/notifications/notification-navigation.ts"
  - "apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts"
severity: user-facing
source: enriched
---

# fix(notifications): name a channel from a notification before it loads

[#12530](https://github.com/macro-inc/macro/pull/12530), merged 2026-11-30.

## Symptom

A channel opened from a notification could appear as “New Channel” while its directory entry loaded.

## Root cause

The channel header read only the asynchronous directory name even though the notification opener had the name already.

## Fix

The preview target and split entry state carry a fallback name from the opener. `channel-block-name.ts` uses it until the directory provides the current name.

## How it was found

Opening a channel from the development Notifications inbox reproduced the interim title, which persisted while cache reads were stalled.

## Prevention

`apps/web/src/features/block-channel/component/channel-block-name.test.tsx` and notification navigation tests cover the fallback.

## Prior art

None found.

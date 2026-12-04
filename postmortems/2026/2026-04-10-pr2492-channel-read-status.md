---
pr: 2492
title: "fix: channel read status"
date: 2026-04-10
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/app-sidebar/utils.ts"
  - "js/app/packages/entity/src/utils/filter.ts"
  - "js/app/packages/entity/src/utils/notification.ts"
  - "js/app/packages/notifications/components/MarkMessageNotifications.tsx"
  - "js/app/packages/notifications/index.ts"
  - "js/app/packages/notifications/notification-helpers.ts"
  - "js/app/packages/notifications/notification-navigation.ts"
  - "js/app/packages/notifications/notification-source.ts"
  - "js/app/packages/notifications/notification-stacking.ts"
severity: user-facing
source: enriched
---

# fix: channel read status

[#2492](https://github.com/macro-inc/macro/pull/2492), merged 2026-04-10.

## Symptom

Channel rows could continue to show unread notifications that had already been viewed or marked done.

## Root cause

Unread checks across the entity list and channel notification helpers used different read and metadata conditions.

## Fix

Use `notificationIsRead` for entity unread filtering and consolidate channel type checks in `notifications/notification-helpers.ts`. Reuse channel metadata handling in the sidebar, message read marker, and notification navigation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2482](https://github.com/macro-inc/macro/pull/2482): addressed read-state handling for channel message notifications.

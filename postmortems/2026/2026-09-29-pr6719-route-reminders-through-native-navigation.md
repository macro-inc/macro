---
pr: 6719
title: "fix: route reminders through native navigation"
date: 2026-09-29
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/mobile/mobile-dock-views.ts"
  - "apps/web/src/components/app/mobile/mobile-nav-views.ts"
  - "apps/web/src/components/app/mobile/mobile-page-create-action.ts"
  - "apps/web/src/components/app/previewTarget.ts"
  - "apps/web/src/components/app/sidebar-next/nav-items.test.ts"
  - "apps/web/src/components/app/sidebar-next/nav-items.ts"
  - "apps/web/src/components/app/sidebar-next/use-nav-item-gates.ts"
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/mobile/createMobileSwipeLayout.ts"
  - "apps/web/src/components/app/split-layout/split-router/app-routes.ts"
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/components/entity-detail/EntityDetailBreadcrumbItem.tsx"
  - "apps/web/src/features/block-channel/utils/link.ts"
  - "apps/web/src/features/calendar-view/calendar-navigation.ts"
  - "apps/web/src/features/entity/extractors-notification/notification-copy-link.test.ts"
  - "apps/web/src/features/entity/extractors-notification/notification-copy-link.ts"
  - "apps/web/src/features/home/components/HomeReminderDetailRouteView.tsx"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "apps/web/src/features/home/home-view.tsx"
  - "apps/web/src/features/home/route.tsx"
  - "apps/web/src/features/next-soup/actions/make-copy-link-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-copy-link-action.ts"
  - "apps/web/src/features/next-soup/actions/make-edit-reminder-action.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications/PendingNotificationNavigationEffect.test.tsx"
  - "apps/web/src/features/notifications/PendingNotificationNavigationEffect.tsx"
  - "apps/web/src/features/notifications/notification-navigation.ts"
  - "apps/web/src/features/notifications/notification-platform.ts"
  - "apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts"
  - "apps/web/src/features/notifications/tests/notification-platform.test.ts"
  - "apps/web/src/features/notifications/tests/reminder-navigation.test.ts"
  - "apps/web/src/features/reminders/ReminderEditorSplit.lifecycle.test.tsx"
  - "apps/web/src/features/reminders/ReminderEditorSplit.test.tsx"
  - "apps/web/src/features/reminders/ReminderEditorSplit.tsx"
  - "apps/web/src/features/reminders/reminder-navigation.test.ts"
  - "apps/web/src/features/reminders/reminder-navigation.ts"
  - "apps/web/src/features/reminders/route.tsx"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "apps/web/src/lib/core/hotkey/tokens.ts"
  - "apps/web/src/lib/split-router/router.ts"
  - "apps/web/src/lib/split-router/tests/router.test.ts"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix: route reminders through native navigation

[#6719](https://github.com/macro-inc/macro/pull/6719), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

Reminder navigation encoded detail identity in component aliases and sometimes treated reminder IDs as document IDs.

## Fix

The app adds native reminder list and detail routes and shares `openReminderDetail` across rows, notifications, and links. The split manager applies the destination before startup clears the notification intent.

## How it was found

_not recorded_

## Prevention

`features/reminders/reminder-navigation.test.ts`, `features/notifications/tests/reminder-navigation.test.ts`, and `PendingNotificationNavigationEffect.test.tsx` add coverage for native reminder routing and pending intent.

## Prior art

None found.

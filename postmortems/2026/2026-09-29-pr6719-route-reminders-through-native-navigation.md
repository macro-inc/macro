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
source: backfilled
---

# fix: route reminders through native navigation

[#6719](https://github.com/macro-inc/macro/pull/6719), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- add native reminder list and detail routes at `/app/reminders`, `/app/reminder/:reminderId`, and `/app/home/reminder/:reminderId`
- route Home, list rows, notifications, commands, copied links, and new tabs through Split Manager's content navigator and shared reminder claims
- use the lightweight shared `ReminderDetails` editor with explicit source navigation and useful unavailable/access fallbacks, without treating reminder IDs as document IDs
- expose reminders in desktop and mobile navigation behind `enable-reminders`
- keep startup notification intents until the destination is actually applied, including router startup/replacement and mobile promotion
- make a full native cutover: reminder-specific component aliases, encoded component identities, redirects, and Home query fallbacks are intentionally unsupported

## How it was found

_not recorded_

## Prevention

- focused Vitest: 14 files / 322 tests
- upstream manager/router Vitest: 6 files / 288 tests
- `NODE_OPTIONS=--max-old-space-size=12288 bun run type-check`
- `just check`
- `git diff --check`
- production-built real-component browser fixture on owned port 3015: standalone editor and inaccessible fallback rendered, canonical native URL passed, reminder reads were intercepted, no writes were made, and zero document requests occurred

The full app preview is owned by the integration stack and was not modified.

## Prior art

_not recorded_

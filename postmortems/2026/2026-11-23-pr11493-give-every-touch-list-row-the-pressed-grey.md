---
pr: 11493
title: "fix(mobile): give every touch list row the pressed grey"
date: 2026-11-23
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/components/app/mobile/browser-test/email-press.html"
  - "apps/web/src/components/app/mobile/browser-test/email-press.tsx"
  - "apps/web/src/components/app/mobile/browser-test/long-press-tap.browser.e2e.ts"
  - "apps/web/src/components/app/mobile/browser-test/playwright.config.ts"
  - "apps/web/src/components/app/mobile/browser-test/row-press.browser.e2e.ts"
  - "apps/web/src/components/app/mobile/browser-test/row-press.html"
  - "apps/web/src/components/app/mobile/browser-test/row-press.tsx"
  - "apps/web/src/components/app/mobile/rowPress.test.ts"
  - "apps/web/src/components/app/mobile/rowPress.ts"
  - "apps/web/src/components/ui/components/CommandMenuPrimitives.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/components/archived-row/root.tsx"
  - "apps/web/src/features/agents-view/phone-list.tsx"
  - "apps/web/src/features/agents-view/views/shared/phone-conversation-row/phone-conversation-row.tsx"
  - "apps/web/src/features/channels-view/components/ChannelFeedRow.tsx"
  - "apps/web/src/features/channels-view/components/ChannelPins.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.test.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelRailItems.tsx"
  - "apps/web/src/features/crm/views/record-row.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/entity/composed/ListEntity.tsx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-navigation-touch-highlight.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/InboxListEntity.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/tasks/TaskListEntity.tsx"
  - "apps/web/src/features/notifications-inbox/components/notification-row.tsx"
  - "apps/web/src/features/notifications-inbox/components/notification-stack-item.tsx"
  - "apps/web/src/features/projects/project-row.tsx"
  - "apps/web/src/features/routines/components/routine-row.tsx"
  - "apps/web/src/features/soup/SoupEntityContextMenu.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListEntity.tsx"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/core/component/ContextMenu.tsx"
  - "apps/web/src/lib/core/directive/touchHandler.ts"
severity: user-facing
source: enriched
---

# fix(mobile): give every touch list row the pressed grey

[#11493](https://github.com/macro-inc/macro/pull/11493), merged 2026-11-23.

## Symptom

Touch rows in Chat and several other views had no pressed gray fill. Home could flash
the fill when a touch turned into a scroll.

## Root cause

The old listener was list-local, and its CSS painted descendants of a pressed Soup row.
Channel rows could put the surface and row marker on the same element.

## Fix

`apps/web/src/components/app/mobile/rowPress.ts` installs shared press handling at the
document level through `Layout.tsx`. Marked surfaces and Soup rows use the common timing
and clear their press state on scrolling, cancellation, or menu activation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/mobile/rowPress.test.ts` covers press logic, and
`browser-test/row-press.browser.e2e.ts` verifies the fill across real touch list
surfaces.

## Prior art

None found.

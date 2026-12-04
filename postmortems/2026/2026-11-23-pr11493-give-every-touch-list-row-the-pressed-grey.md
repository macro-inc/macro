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
source: backfilled
---

# fix(mobile): give every touch list row the pressed grey

[#11493](https://github.com/macro-inc/macro/pull/11493), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

On touch, Chat's conversation rows and favorite pins showed no grey while pressed; Home's rows did. Home's grey came from a per-list touch listener plus a CSS rule that only painted surfaces *inside* the pressed `[data-soup-entity]` element. The Channels feed row (flag on and off) carried that attribute and its surface on the same element, so the `touch-highlight` class landed and nothing painted. Tasks, Drive, the channel Calls tab, Search, Projects, Agents, the Notifications inbox and Soup lists on tablets got no pressed state at all, and Home's 20ms delay flashed a row when a press turned into a scroll.

Task: https://macro.com/app/task/01a1f4bc-aeba-724e-960e-51d12fb75b0f

## Fix

One document-level listener (`components/app/mobile/rowPress.ts`, installed from `Layout`) replaces the per-list `soupNavigationTouchHighlight`. A row opts in by marking the element that paints it `data-press-surface`, or by sitting in a `[data-soup-entity]` row container. Timing follows UIKit table rows:

```
touchstart ─┬─ 100ms still ──────────► grey ─ lift ─► hold 350ms ─► clear
            ├─ lift < 100ms ─ click ─► grey ─────────► hold 350ms ─► clear
            ├─ lift < 100ms, no click (tap that stopped a scroll) ─► nothing
            ├─ move > 5px / 2nd finger / touchcancel ──────────────► clear
            └─ long press opens the row's menu ────────────────────► clear
click that navigates ─ holdRowPress ─► grey until navigation settles (≥500ms)
```

`index.css` lays the hover tint twice over each press surface and swipe layer as background images: the grey Home's rows have always shown (their row and swipe layer each took one hover tint). As images, the row's own fill (selected, unread) stays underneath; an opaque swipe layer hides the surface's copy, so a row shows one grey edge to edge.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/browser-test/email-press.html`
- `apps/web/src/components/app/mobile/browser-test/email-press.tsx`
- `apps/web/src/components/app/mobile/browser-test/long-press-tap.browser.e2e.ts`
- `apps/web/src/components/app/mobile/browser-test/playwright.config.ts`
- `apps/web/src/components/app/mobile/browser-test/row-press.browser.e2e.ts`
- `apps/web/src/components/app/mobile/browser-test/row-press.html`
- `apps/web/src/components/app/mobile/browser-test/row-press.tsx`
- `apps/web/src/components/app/mobile/rowPress.test.ts`
- `apps/web/src/features/channels-view/components/ChannelsMobileView.test.tsx`

## Prior art

_not recorded_

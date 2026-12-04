---
pr: 11402
title: "fix(mobile): close open sheets when the app navigates"
date: 2026-11-19
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/mobile/close-on-navigation.test.tsx"
  - "apps/web/src/components/app/mobile/close-on-navigation.ts"
  - "apps/web/src/components/app/mobile/navigation-browser-test/fixture.tsx"
  - "apps/web/src/components/app/mobile/navigation-browser-test/index.html"
  - "apps/web/src/components/app/mobile/navigation-browser-test/playwright.config.ts"
  - "apps/web/src/components/app/mobile/navigation-browser-test/sheets-close-on-navigation.browser.e2e.ts"
  - "apps/web/src/components/app/mobile/navigation-browser-test/stand-ins/block-effect-runner.tsx"
  - "apps/web/src/components/app/mobile/navigation-browser-test/stand-ins/block-loader.tsx"
  - "apps/web/src/components/app/mobile/navigation-browser-test/stand-ins/split-panel.tsx"
  - "apps/web/src/components/app/mobile/navigation-browser-test/vite.config.ts"
  - "apps/web/src/components/ui/components/Dialog.tsx"
  - "apps/web/src/features/email-view/components/EmailFilterDrawer.tsx"
  - "apps/web/src/features/notifications/PendingNotificationNavigationEffect.test.tsx"
  - "apps/web/src/features/notifications/PendingNotificationNavigationEffect.tsx"
  - "apps/web/src/features/sharing/native-share-sheet/NativeShareSheet.tsx"
  - "apps/web/src/features/tasks-view/components/TasksFilterDrawer.tsx"
  - "apps/web/src/lib/core/mobile/IosPushNotificationModal.tsx"
  - "apps/web/src/lib/core/mobile/IpadUnsupportedDialog.tsx"
severity: user-facing
source: backfilled
---

# fix(mobile): close open sheets when the app navigates

[#11402](https://github.com/macro-inc/macro/pull/11402), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

An open mobile sheet stayed over the page the app navigated to. The reported
case: a sheet was open, the app went to the background, and tapping a message
notification opened the channel behind the sheet. Task: https://macro.com/app/task/01a1f0c2-f308-7d4f-aeca-e670894dff93

Sheets (`MobileDrawer`, and through it picker sheets, confirm drawers, the
Share drawer, event details and every phone `Dialog`) are portaled to `body`
and close only from their own controls, a scrim tap, or their owner
unmounting. Nothing closed them on navigation, and the owner usually survives
it:

- A warm notification tap opens the channel as a new pane in front, or brings
  an open one forward. The phone pane stack keeps the pane behind mounted for
  swipe-back and only marks it `inert`; its sheet sits outside the pane, so it
  stayed above the new front pane, interactive, with its scroll lock and focus
  trap.
- Sheets owned by app chrome (Settings, Create, dock menus) never unmount, so
  links, agent navigation and the dock left them open too.

## Fix

A sheet closes when the page under it changes, with the same close request a
scrim tap sends (`onOpenChange(false)`):

```
open sheet  ──records──▶  page it opened over (the view mounted in the active pane)
navigation  ──changes──▶  page  ──▶  request close  ──▶  owner closes
                                                         (or refuses / confirms, as for a scrim tap)
notification tap ──▶ closeSheetsForNavigation() before navigating
                     (it may land on the page already shown)
```

- Search changes (filters, a target message) and a pane adopting its
  content's real id (a provisioned agent session) keep the mounted view, so
  those sheets stay open.
- An owner that refuses a close is asked again only on the next navigation.
- A sheet the destination opens on arrival records the new page and stays.
- A sheet opened before any page showed (startup) is left to its owner until
  an explicit `closeSheetsForNavigation`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/close-on-navigation.test.tsx`
- `apps/web/src/components/app/mobile/navigation-browser-test/sheets-close-on-navigation.browser.e2e.ts`
- `apps/web/src/features/notifications/PendingNotificationNavigationEffect.test.tsx`

## Prior art

_not recorded_

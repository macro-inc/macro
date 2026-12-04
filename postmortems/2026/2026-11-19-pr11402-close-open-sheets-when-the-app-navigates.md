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
source: enriched
---

# fix(mobile): close open sheets when the app navigates

[#11402](https://github.com/macro-inc/macro/pull/11402), merged 2026-11-19.

## Symptom

An open mobile sheet could stay on top after a notification opened another page.

## Root cause

The sheet was portaled outside its still-mounted pane and only closed through its own dismissal or owner unmount.

## Fix

`close-on-navigation.ts` provides shared dismissal for `MobileDrawer.tsx` and touch dialogs when navigation changes the visible page. Notification navigation dismisses sheets before routing, and designated sheets can opt out.

## How it was found

A report described tapping a message notification and finding the original sheet still over the newly opened channel.

## Prevention

`close-on-navigation.test.tsx` and `navigation-browser-test/sheets-close-on-navigation.browser.e2e.ts` cover navigation-driven dismissal.

## Prior art

None found.

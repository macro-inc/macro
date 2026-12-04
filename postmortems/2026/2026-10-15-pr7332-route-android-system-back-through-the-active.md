---
pr: 7332
title: "fix(mobile): route Android system Back through the active split view"
date: 2026-10-15
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/back-interceptor.ts"
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/app/split-layout/mobile/MobileSplitContainer.tsx"
  - "apps/web/src/components/app/split-layout/tests/mobile-split-back.test.tsx"
  - "apps/web/src/features/email-compose/browser-test/android-back-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/android-back.browser.e2e.ts"
  - "apps/web/src/features/email-compose/browser-test/fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/index.html"
  - "apps/web/src/features/email-compose/browser-test/split-panel-stub.tsx"
  - "apps/web/src/features/email-compose/browser-test/vite.config.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(mobile): route Android system Back through the active split view

[#7332](https://github.com/macro-inc/macro/pull/7332), merged 2026-10-15.

## Symptom

On the native Android app, the system Back button skipped the mobile email composer's draft confirmation.

`useSplitBackInterceptor` lets the active view claim a Back press — the mobile composer uses it to open **Draft options** (**Delete Draft** / **Save Draft**) when the draft has unsaved edits. The split header's back button and the panel controller both consult that interceptor, but the Android wiring added in #7237 (`MobileSplitContainer` → `useAndroidBackNavigation`) called `mobileSwipeLayout.swipeBack()` directly. So on Android, tapping the back arrow prompted and pressing the hardware/gesture Back silently left the composer.

## Root cause

_not recorded_

## Fix

- Added `runSplitBack` to `back-interceptor.ts`: one place that resolves a committed Back press (guard on `canGoBack`, then the active view's interceptor, then navigation).
- `MobileSplitContainer`'s Android Back handler and `SplitBackButton` both go through it. Returning `false` still leaves root Back to Android, so `moveTaskToBack` is unchanged.
- `SplitPanel`'s controller keeps its existing inline check; its `goBack` has no `canGoBack` guard today and I did not want to change that behavior here.

## How it was found

_not recorded_

## Prevention

Unit test `src/components/app/split-layout/tests/mobile-split-back.test.tsx` drives the real `useAndroidBack` bridge and the real container: navigates when nothing claims the press, defers to a claiming view, navigates when the view declines, and leaves root Back to Android without consulting the view.

Browser test `src/features/email-compose/browser-test/android-back.browser.e2e.ts` runs the real `createEmailComposer` controller, the real `useSplitBackInterceptor`, the real `MobileDrawer`, and the real `MobileSplitContainer` in Chromium with the Tauri Android globals in place, then dispatches the same `android-back` event `MobilePlugin.kt` sends. It needed two small harness changes: the `@ui` alias is now exact-match so `@ui/…` subpaths reach the real components, and a resolver stub keeps the fixture from mounting the real `SplitPanel`.

Both suites fail on `main` and pass with the fix:

| | Back on an edited draft |
| --- | --- |
| Before | [Composer left immediately, back at the mail list](https://cursor.com/agents/bc-012d34d0-a02b-4474-be71-233107d34961/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fandroid-back-before.png) |
| After | [Draft options sheet with Delete Draft and Save Draft](https://cursor.com/agents/bc-012d34d0-a02b-4474-be71-233107d34961/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fandroid-back-after.png) |

[android-back-draft-prompt.mp4](https://cursor.com/agents/bc-012d34d0-a02b-4474-be71-233107d34961/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fandroid-back-draft-prompt.mp4)

Also ran: full `apps/web` vitest suite (1135 files / 10482 tests), the whole email-compose Playwright suite (12 tests), `tsc --noEmit`, and `just check`.

## Prior art

_not recorded_

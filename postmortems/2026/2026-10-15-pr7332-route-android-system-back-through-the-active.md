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
source: enriched
---

# fix(mobile): route Android system Back through the active split view

[#7332](https://github.com/macro-inc/macro/pull/7332), merged 2026-10-15.

## Symptom

Android system Back could leave the email composer without showing the unsaved-draft prompt.

## Root cause

`MobileSplitContainer` sent system Back directly to `swipeBack`, bypassing the active view's `useSplitBackInterceptor` callback.

## Fix

`back-interceptor.ts` adds `runSplitBack` to consult the interceptor before navigating. The Android handler and `SplitBackButton` both use it.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/split-layout/tests/mobile-split-back.test.tsx` covers claimed and unclaimed Back events. `apps/web/src/features/email-compose/browser-test/android-back.browser.e2e.ts` covers the draft prompt.

## Prior art

- [#7237](https://github.com/macro-inc/macro/pull/7237): Added the Android Back wiring that bypassed the interceptor.

---
pr: 9230
title: "fix(toasts): simplify mobile dismissal and task actions"
date: 2026-10-30
area: "toasts"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/browser-test/creation-and-toasts.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/creation-and-toasts.tsx"
  - "apps/web/src/features/task-composer/primitives/task-composer.ts"
  - "apps/web/src/lib/core/component/Toast/Toast.test.tsx"
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(toasts): simplify mobile dismissal and task actions

[#9230](https://github.com/macro-inc/macro/pull/9230), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Mobile toasts show a corner close button despite supporting swipe dismissal, accept only left swipes, and remain visible after opening a created task. The task toast also offers a split action on touch devices, which have no split layout.

## Fix

- Hide corner close buttons on mobile toasts and support swiping left or right using the existing dismissal threshold and animation.
- Keep only “Open” on touch-device task toasts and dismiss the toast before either task-opening action navigates.
- Cover both swipe directions, ignored short and vertical gestures, prompt actions, and dismissal callbacks in the browser suite.
- Update the toast guidance and Tasks walkthrough.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/browser-test/creation-and-toasts.browser.e2e.ts`
- `apps/web/src/components/view-shell/browser-test/creation-and-toasts.tsx`
- `apps/web/src/lib/core/component/Toast/Toast.test.tsx`

## Prior art

_not recorded_

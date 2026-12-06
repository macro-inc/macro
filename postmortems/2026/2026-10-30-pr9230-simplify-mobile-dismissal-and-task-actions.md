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
source: enriched
---

# fix(toasts): simplify mobile dismissal and task actions

[#9230](https://github.com/macro-inc/macro/pull/9230), merged 2026-10-30.

## Symptom

Phone toasts dismissed only to the left, and a task-created toast could remain after opening the task or offer an unavailable split action.

## Root cause

The toast swipe handler accepted one direction, and task toast actions did not dismiss before navigating or account for touch layout.

## Fix

Allow left and right dismissal and hide mobile corner close controls. In `task-composer.ts`, keep only Open on touch devices and dismiss the toast before navigation.

## How it was found

_not recorded_

## Prevention

Add gesture and action coverage in `components/view-shell/browser-test/creation-and-toasts.browser.e2e.ts` and update `Toast.test.tsx`.

## Prior art

None found.

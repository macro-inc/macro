---
pr: 9265
title: "fix(notifications): keep phone prompts under open sheets and pickers"
date: 2026-11-02
area: "notifications"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/browser-test/fixture.tsx"
  - "apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts"
  - "apps/web/src/features/notifications/components/BrowserNotificationModal.test.tsx"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/core/component/Toast/Toast.test.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "docs/agent-guide/settings.md"
  - "docs/agent-guide/toasts.md"
severity: user-facing
source: enriched
---

# fix(notifications): keep phone prompts under open sheets and pickers

[#9265](https://github.com/macro-inc/macro/pull/9265), merged 2026-11-02.

## Symptom

Phone prompts could cover open sheets and fields in nested pickers.

## Root cause

Prompts and transient toasts shared a fixed stacking context above the modal stack.

## Fix

Split the phone toast stacks in `ToastRegion.tsx` and position persistent prompts below modals with the new index CSS layer. Offset prompts by the measured height of transient toasts.

## How it was found

_not recorded_

## Prevention

Add coverage in `components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts` and update `Toast.test.tsx` and `BrowserNotificationModal.test.tsx`.

## Prior art

- [#8840](https://github.com/macro-inc/macro/pull/8840): Removed the previous selector that hid the prompt around modals.
- [#8641](https://github.com/macro-inc/macro/pull/8641): Earlier fix for phone prompts covering open drawers.

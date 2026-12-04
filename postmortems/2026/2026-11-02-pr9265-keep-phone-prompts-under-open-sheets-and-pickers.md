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
source: backfilled
---

# fix(notifications): keep phone prompts under open sheets and pickers

[#9265](https://github.com/macro-inc/macro/pull/9265), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

At phone width, persistent prompts such as Enable Browser Notifications draw over open sheets, hiding the rows beneath them and the search field of a picker opened from the Properties sheet.

Prompts share a fixed stack with transient toasts on `z-toast-region` (250), above the modal stack (`z-modal`, 110). They used to hide through a `body:has()` rule, which #8840 removed because it made typing lag; an ast-grep rule now bans that selector, so the stacking itself has to be right.

## Fix

`position: fixed` always creates a stacking context, so one container cannot put prompts under sheets and toasts over them. The phone stack is now two fixed stacks, with a new token for the lower one:

```
z-toast-region          (250)  transient toast, upload progress
z-action-menu           (150)  menus
z-modal                 (110)  sheets, their scrims, pickers
z-mobile-prompt-region   (95)  prompts, reminders
z-float                  (90)  floating widgets
z-mobile-nav-bar         (24)  dock
```

Prompts used to clear a notice by sharing its flex column, so the prompt stack now measures the transient stack with `createElementSize` and lifts itself by that height.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/browser-test/fixture.tsx`
- `apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts`
- `apps/web/src/features/notifications/components/BrowserNotificationModal.test.tsx`
- `apps/web/src/lib/core/component/Toast/Toast.test.tsx`

## Prior art

_not recorded_

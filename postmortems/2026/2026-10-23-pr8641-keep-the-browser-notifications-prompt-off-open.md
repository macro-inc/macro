---
pr: 8641
title: "fix(notifications): keep the browser notifications prompt off open drawers on phones"
date: 2026-10-23
area: "notifications"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/features/notifications/components/BrowserNotificationModal.test.tsx"
  - "apps/web/src/features/notifications/components/BrowserNotificationModal.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(notifications): keep the browser notifications prompt off open drawers on phones

[#8641](https://github.com/macro-inc/macro/pull/8641), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

On a phone, the Enable Browser Notifications prompt covered the lower controls of the calendar event drawer (attendee actions, Going?), the shared-event sheet and other bottom sheets until it was answered. It was a persistent toast placed in the transient toast region, which sits above every layer.

## Fix

- The prompt goes to the prompt region, like the other persistent prompts (`useKeyedPersistentToasts`), so only one prompt card shows at a time.
- On phones the prompt region hides while a modal layer is open (`body:has([aria-modal=true])`, which covers corvu drawers, sheets and Kobalte dialogs) and comes back when it closes. Transient toasts keep showing above sheets, since they report what was just done in them.
- The settings agent guide and the mobile rule describe it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications/components/BrowserNotificationModal.test.tsx`

## Prior art

_not recorded_

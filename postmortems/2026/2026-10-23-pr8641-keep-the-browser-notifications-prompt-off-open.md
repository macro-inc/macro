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
source: enriched
---

# fix(notifications): keep the browser notifications prompt off open drawers on phones

[#8641](https://github.com/macro-inc/macro/pull/8641), merged 2026-10-23.

## Symptom

On phones, the browser notification prompt covered controls inside calendar drawers and other bottom sheets.

## Root cause

`BrowserNotificationModal.tsx` created a persistent toast in the transient region, which sits above modal layers.

## Fix

The toast is sent to the prompt region for its platform. `ToastRegion.tsx` hides the mobile prompt region while an ARIA modal is open and shows it again after closure.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/notifications/components/BrowserNotificationModal.test.tsx` covers prompt toast behavior.

## Prior art

None found.

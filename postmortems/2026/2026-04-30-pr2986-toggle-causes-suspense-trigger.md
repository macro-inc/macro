---
pr: 2986
title: "fix(notifications): toggle causes suspense trigger"
date: 2026-04-30
area: "notifications"
crates: []
paths:
  - "js/app/packages/notifications/components/PlatformNotificationProvider.tsx"
  - "js/app/packages/notifications/notification-settings.ts"
severity: user-facing
source: enriched
---

# fix(notifications): toggle causes suspense trigger

[#2986](https://github.com/macro-inc/macro/pull/2986), merged 2026-04-30.

## Symptom

Toggling notification settings could trigger a Suspense fallback.

## Root cause

The platform notification context exposed the permission resource, so consumers could read a pending resource during an update.

## Fix

Expose an accessor in `PlatformNotificationProvider.tsx` that returns `permission.latest` or the default state. `notification-settings.ts` consumes that accessor.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 8456
title: "fix(notifications): hide email sidebar badge when email notifications disabled"
date: 2026-10-21
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/use-navigation-unread.test.ts"
  - "apps/web/src/components/app/use-navigation-unread.ts"
severity: user-facing
source: backfilled
---

# fix(notifications): hide email sidebar badge when email notifications disabled

[#8456](https://github.com/macro-inc/macro/pull/8456), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Users who disable email notifications (`new_email` type) in Settings → Notifications expect the email sidebar badge to also disappear. Previously, the sidebar badge was based on unread email count independent of notification preferences, which was confusing — it looked like a notification even after the user disabled email notifications.

Reported by a user: "I turned it off and I still get an email icon notification, which I'd prefer off."

## Fix

- Read user's notification type preferences in `useNavigationUnread`
- When `new_email` is in the disabled types list, return `false` for the email badge
- Added test case to verify the new behavior

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/use-navigation-unread.test.ts`

## Prior art

_not recorded_

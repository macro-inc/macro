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
source: enriched
---

# fix(notifications): hide email sidebar badge when email notifications disabled

[#8456](https://github.com/macro-inc/macro/pull/8456), merged 2026-10-21.

## Symptom

The Mail sidebar badge could remain visible after a user disabled New email notifications.

## Root cause

`useNavigationUnread` computed the email badge from unread counts without reading notification type preferences.

## Fix

`use-navigation-unread.ts` checks `disabled_types` from the preferences query. When `new_email` is disabled, it suppresses the mail badge even with unread mail.

## How it was found

A user reported still seeing the email indicator after disabling notifications.

## Prevention

`apps/web/src/components/app/use-navigation-unread.test.ts` verifies the badge clears when `new_email` is disabled.

## Prior art

None found.

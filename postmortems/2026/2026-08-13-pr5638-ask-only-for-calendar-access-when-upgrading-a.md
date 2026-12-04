---
pr: 5638
title: "fix(auth): ask only for calendar access when upgrading a connected inbox"
date: 2026-08-13
area: "auth"
crates:
  - "authentication_service"
  - "web"
paths:
  - "apps/web/src/features/auth/CalendarPermissionPrompt.tsx"
  - "apps/web/src/features/calendar/CalendarSetupStatus.tsx"
  - "apps/web/src/features/settings/Email.tsx"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/queries/auth/gmail-link.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/initGmailLinkParams.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "services/authentication_service/src/api/link/gmail.rs"
  - "services/authentication_service/src/api/link/gmail/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): ask only for calendar access when upgrading a connected inbox

[#5638](https://github.com/macro-inc/macro/pull/5638), merged 2026-08-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adding calendar to an already-connected inbox now shows only the calendar permissions instead of re-consenting to Gmail and Contacts, via Google's incremental authorization — `/link/gmail` takes a `scopes` shape (`gmail`, `gmail_and_calendar`, `calendar`) in place of the `include_calendar` flag, and the calendar upgrade requests the calendar scopes plus the `openid email` the callback needs to resolve the account from the id_token.

Also fixes the settings Enable calendar button, which called `onReconnect` and requested no calendar access at all, so it could never clear the `needs_calendar_permission` state that made it appear.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

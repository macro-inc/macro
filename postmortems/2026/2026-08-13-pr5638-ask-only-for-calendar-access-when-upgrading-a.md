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
source: enriched
---

# fix(auth): ask only for calendar access when upgrading a connected inbox

[#5638](https://github.com/macro-inc/macro/pull/5638), merged 2026-08-13.

## Symptom

Adding calendar access to an already connected inbox re-requested mailbox permissions. The settings button could also leave calendar permission missing.

## Root cause

`/link/gmail` exposed only an `include_calendar` flag, and the settings action used the mailbox reconnect path without requesting calendar access.

## Fix

The endpoint accepts explicit mailbox, combined, or calendar scope modes. The settings button and calendar-only upgrade use the calendar mode, with the identity scopes needed by the callback.

## How it was found

_not recorded_

## Prevention

`services/authentication_service/src/api/link/gmail/test.rs` updates OAuth scope tests for the explicit modes.

## Prior art

- [#5602](https://github.com/macro-inc/macro/pull/5602): first restricted calendar scopes to explicit setup flows.

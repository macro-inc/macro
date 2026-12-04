---
pr: 5602
title: "fix(auth): request Google Calendar scope only on explicit opt-in"
date: 2026-08-12
area: "auth"
crates:
  - "authentication_service"
  - "web"
paths:
  - "apps/web/src/features/auth/CalendarPermissionPrompt.tsx"
  - "apps/web/src/features/calendar/CalendarSetupStatus.tsx"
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

# fix(auth): request Google Calendar scope only on explicit opt-in

[#5602](https://github.com/macro-inc/macro/pull/5602), merged 2026-08-12.

## Symptom

Connecting an email inbox could request calendar access even when the user had not chosen a calendar setup action.

## Root cause

`/link/gmail` appended the calendar scope whenever its feature setting was enabled.

## Fix

Require an explicit `include_calendar` parameter as well as the feature setting. Pass the opt-in from `CalendarPermissionPrompt.tsx` and `CalendarSetupStatus.tsx`.

## How it was found

_not recorded_

## Prevention

Updated consent-scope tests in `services/authentication_service/src/api/link/gmail/test.rs`.

## Prior art

None found.

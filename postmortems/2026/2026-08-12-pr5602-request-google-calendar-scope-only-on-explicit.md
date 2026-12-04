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
source: backfilled
---

# fix(auth): request Google Calendar scope only on explicit opt-in

[#5602](https://github.com/macro-inc/macro/pull/5602), merged 2026-08-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`/link/gmail` no longer appends the Google Calendar scope to every consent when `CALENDAR_SCOPE_ENABLED` is set — callers must pass `include_calendar=true`, which only the calendar entry points (per-inbox upgrade prompt, calendar setup CTAs) do, so plain Gmail connects never request calendar access.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

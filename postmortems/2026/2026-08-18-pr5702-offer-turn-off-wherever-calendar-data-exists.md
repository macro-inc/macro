---
pr: 5702
title: "fix(calendar): offer turn-off wherever calendar data exists"
date: 2026-08-18
area: "calendar"
crates:
  - "email_db_client"
  - "email_service"
  - "models_email"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-f5a596b0285397ce7c4c28341482986d8f943f497d79190ed37bd271448864ba.json"
  - "apps/web/src/features/calendar/TurnOffCalendarDialog.tsx"
  - "apps/web/src/features/settings/Email.tsx"
  - "apps/web/src/lib/queries/email/link.test.tsx"
  - "apps/web/src/lib/queries/email/link.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/link.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "crates/email_db_client/src/links/get.rs"
  - "crates/email_db_client/src/links/get/test.rs"
  - "crates/models_email/src/email/api/link.rs"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "services/email_service/src/api/email/links/list.rs"
severity: user-facing
source: enriched
---

# fix(calendar): offer turn-off wherever calendar data exists

[#5702](https://github.com/macro-inc/macro/pull/5702), merged 2026-08-18.

## Symptom

Some inboxes still had synced calendar events but offered no way to turn calendar off after their scope requirements changed.

## Root cause

The settings row and calendar menu relied on current calendar permissions, which could fail even with an existing calendar account row.

## Fix

Return `has_calendar_data` from the email links list and include it in the turn-off eligibility checks in `TurnOffCalendarDialog.tsx` and `Email.tsx`. The control is available for an inbox with an existing calendar account.

## How it was found

_not recorded_

## Prevention

`crates/email_db_client/src/links/get/test.rs` adds `fetch_inbox_details_reports_calendar_data_from_the_account_row`. Update `link.test.tsx` for the new field.

## Prior art

None found.

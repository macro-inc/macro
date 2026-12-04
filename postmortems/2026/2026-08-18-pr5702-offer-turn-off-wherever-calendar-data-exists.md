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
source: backfilled
---

# fix(calendar): offer turn-off wherever calendar data exists

[#5702](https://github.com/macro-inc/macro/pull/5702), merged 2026-08-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The turn-off control appeared only while an inbox's recorded scopes satisfied the current capability check, so an inbox that synced under an earlier scope set — as every calendar grant made before the scopes were narrowed did — kept its events in Macro with no way to remove them. Removing calendar data now follows the data: the links list reports whether a calendar account exists for the inbox, and the settings row and the calendar view's menu both offer turn-off on that.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/link.test.tsx`

## Prior art

_not recorded_

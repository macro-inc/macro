---
pr: 7398
title: "fix(calendar): restore access and clarify sync progress"
date: 2026-10-05
area: "calendar"
crates:
  - "macro_db_client"
  - "web"
paths:
  - "apps/web/src/features/auth/CalendarPermissionPrompt.tsx"
  - "apps/web/src/features/auth/EmailAuth.test.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/features/auth/GmailReauthenticationPrompt.tsx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar-view/components/SetupStatus.tsx"
  - "apps/web/src/features/calendar-view/components/SyncStatus.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/calendar/components/TurnOffCalendarDialog.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-accounts.test.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-accounts.ts"
  - "apps/web/src/features/settings/Email.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.tsx"
  - "apps/web/src/lib/core/email-link/consent.test.ts"
  - "apps/web/src/lib/core/email-link/consent.ts"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/queries/auth/gmail-link.ts"
  - "apps/web/src/lib/queries/email/link.test.tsx"
  - "apps/web/src/lib/queries/email/link.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "crates/macro_db_client/migrations/20261002191525_calendar_event_source_reference_indexes.sql"
  - "crates/macro_db_client/migrations/20261002191555_calendar_event_schedule_source_index.sql"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(calendar): restore access and clarify sync progress

[#7398](https://github.com/macro-inc/macro/pull/7398), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/EmailAuth.test.tsx`
- `apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts`
- `apps/web/src/features/calendar/hooks/use-calendar-accounts.test.ts`
- `apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx`
- `apps/web/src/lib/core/email-link/consent.test.ts`
- `apps/web/src/lib/queries/email/link.test.tsx`

## Prior art

_not recorded_

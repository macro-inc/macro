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
source: enriched
---

# fix(calendar): restore access and clarify sync progress

[#7398](https://github.com/macro-inc/macro/pull/7398), merged 2026-10-05.

## Symptom

Reconnecting an inbox could restore email without calendar access. Disable could expose re-enable while deletion still held a lock, and AI event drafts could choose a different inbox.

## Root cause

Reconnect omitted calendar consent for previously enabled accounts, the disable UI did not wait for deletion, and two event-source foreign keys were missing indexes.

## Fix

Restore calendar consent on applicable reconnects while respecting opt-outs. Keep disable pending and index the event-source foreign keys. Show consent and backfill progress, and require a primary calendar or an explicit alternate for AI event drafts.

## How it was found

A trace showed calendar disable taking about 90 seconds.

## Prevention

Updated calendar consent, callback, account hooks, and draft composer tests, including `consent.test.ts`, `EmailAuth.test.tsx`, and `DraftComposer.test.tsx`.

## Prior art

- [#5638](https://github.com/macro-inc/macro/pull/5638): Scoped consent for calendar upgrades on an already connected inbox.

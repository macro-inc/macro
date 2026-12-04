---
pr: 8780
title: "fix(settings): make account settings provider-neutral for Outlook"
date: 2026-10-25
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/tour.ts"
  - "apps/web/src/features/calendar/calendar-settings.test.tsx"
  - "apps/web/src/features/calendar/calendar-settings.tsx"
  - "apps/web/src/features/calendar/components/connected-calendars.tsx"
  - "apps/web/src/features/settings/Email.tsx"
  - "apps/web/src/features/settings/core/initial-sync.test.ts"
  - "apps/web/src/features/settings/core/initial-sync.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(settings): make account settings provider-neutral for Outlook

[#8780](https://github.com/macro-inc/macro/pull/8780), merged 2026-10-25.

## Symptom

Outlook inboxes could finish importing without showing Initial sync complete. Connect Calendar could also open a new provider flow instead of reauthorizing the chosen account.

## Root cause

Settings waited for a completed Gmail-style backfill even for Outlook. The calendar enable callback did not receive the selected account.

## Fix

`initial-sync.ts` treats an up-to-date Outlook inbox as imported while requiring the Gmail backfill check for Gmail. `calendar-settings.tsx` sends the selected account's provider and consent options, and the connected-calendars component passes through the account.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/core/initial-sync.test.ts` covers provider-specific completion. `apps/web/src/features/calendar/calendar-settings.test.tsx` covers consent for the selected account.

## Prior art

None found.

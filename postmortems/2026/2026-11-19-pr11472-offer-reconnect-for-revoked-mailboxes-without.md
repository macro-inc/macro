---
pr: 11472
title: "fix(calendar): offer reconnect for revoked mailboxes without calendar"
date: 2026-11-19
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/hooks/use-calendar-accounts.test.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-accounts.ts"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/setup-cards.md"
severity: user-facing
source: enriched
---

# fix(calendar): offer reconnect for revoked mailboxes without calendar

[#11472](https://github.com/macro-inc/macro/pull/11472), merged 2026-11-19.

## Symptom

A revoked mailbox without calendar access showed Enable or Turn On instead of Reconnect in the calendar sidebar and settings.

## Root cause

`toCalendarAccounts` checked missing calendar access before checking `needs_reauth`.

## Fix

The mapper prioritizes the revoked mailbox state and returns reconnect even when calendar access is missing or disabled. The sidebar card and settings action then use the reconnect labels.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/hooks/use-calendar-accounts.test.ts` covers the revoked cases.

## Prior art

None found.

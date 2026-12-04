---
pr: 8734
title: "fix(email): open Calendar beside the email on shift-click of Open in calendar"
date: 2026-10-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-message/components/calendar-invite-card.tsx"
  - "apps/web/src/features/email-message/core/calendar-invitation.ts"
  - "apps/web/src/features/email-thread/calendar-invitation.test.tsx"
  - "apps/web/src/features/email-thread/calendar-invitation.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(email): open Calendar beside the email on shift-click of Open in calendar

[#8734](https://github.com/macro-inc/macro/pull/8734), merged 2026-10-24.

## Symptom

Shift-clicking Open in calendar on an email invitation replaced the email instead of opening Calendar beside it.

## Root cause

The card action's callback took no event or split preference.

## Fix

The card forwards `openInNewSplit` from Shift and `email-thread/calendar-invitation.tsx` passes the option to navigation. An existing Calendar split can still receive the target.

## How it was found

_not recorded_

## Prevention

`email-thread/calendar-invitation.test.tsx` checks ordinary click and Shift-click.

## Prior art

None found.

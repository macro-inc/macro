---
pr: 9060
title: "fix(email): list a calendar invitation once in View your day"
date: 2026-10-28
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/calendar-invitation-day.test.tsx"
  - "apps/web/src/features/email-thread/calendar-invitation-day.tsx"
  - "apps/web/src/features/email-thread/queries/invitation-conflict.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(email): list a calendar invitation once in View your day

[#9060](https://github.com/macro-inc/macro/pull/9060), merged 2026-10-28.

## Symptom

View your day could list a calendar invitation twice after it was added to the viewer's calendar.

## Root cause

`CalendarInvitationDay` rendered a standalone invitation line even when the day's occurrences already contained the matching copy.

## Fix

`calendar-invitation-day.tsx` marks the matching occurrence as This invitation and omits the standalone row when the match is present. `invitation-conflict.ts` shares occurrence time handling for matching and conflict checks.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-thread/calendar-invitation-day.test.tsx` adds coverage for the invitation agenda and occurrence matching.

## Prior art

None found.

---
pr: 13457
title: "fix(calendar): say what each team sharing level shares"
date: 2026-12-03
area: "calendar"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/features/calendar-team/components/team-sharing-settings.tsx"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "apps/web/tests/calendar-team/browser.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): say what each team sharing level shares

[#13457](https://github.com/macro-inc/macro/pull/13457), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Since the team calendar overlay went away no screen shows a teammate's events, yet the Event details option still said "Teammates see your events". Each Share with teammates option now says what it actually shares (busy time and untitled time off; time off titles plus event details for teammates' agents; nothing), its description moves to an i18n key since the phone settings page is translated, and the calendar docs page gets a Team sharing section.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/calendar-team/browser.ts`

## Prior art

_not recorded_

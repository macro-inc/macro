---
pr: 8942
title: "fix(calendar): keep calendar picker rows across calendar list refetches"
date: 2026-10-28
area: "calendar"
crates:
  - "web"
paths:
  - ".agents/rules/web/data.md"
  - "apps/web/src/features/calendar/components/composer/EventForm.calendar-refetch.test.tsx"
  - "apps/web/src/lib/queries/calendar/calendars.ts"
severity: user-facing
source: enriched
---

# fix(calendar): keep calendar picker rows across calendar list refetches

[#8942](https://github.com/macro-inc/macro/pull/8942), merged 2026-10-28.

## Symptom

The new event calendar picker could close during a refetch, making an Outlook calendar hard to select.

## Root cause

The polled visible calendar query returned new object identities even for unchanged calendars, so the picker remounted its focused row.

## Fix

`calendars.ts` sets `reconcile: 'id'` for both REST and cache query options, preserving row identity across refetches while applying changed values.

## How it was found

A browser test observed the modal scrim receive the click after the picker closed.

## Prevention

`apps/web/src/features/calendar/components/composer/EventForm.calendar-refetch.test.tsx` checks keyboard selection after a list refetch. `.agents/rules/web/data.md` documents reconciliation for polled picker data.

## Prior art

None found.

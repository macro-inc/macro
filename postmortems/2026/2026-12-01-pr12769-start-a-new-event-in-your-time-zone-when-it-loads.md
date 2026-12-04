---
pr: 12769
title: "fix(calendar): start a new event in your time zone when it loads after the composer opens"
date: 2026-12-01
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx"
  - "apps/web/src/features/calendar-time-zone/calendar-time-zone.test.tsx"
  - "apps/web/src/features/calendar-time-zone/calendar-time-zone.tsx"
  - "apps/web/src/features/calendar-time-zone/views/time-zone-prompt.test.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/hooks/use-calendar-ui-flag.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer.ts"
  - "apps/web/src/features/calendar/primitives/create-composer-late-time-zone.ts"
  - "apps/web/src/features/calendar/primitives/create-composer-metadata.ts"
  - "apps/web/src/features/calendar/views/composer/create-standalone-composer-setup.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): start a new event in your time zone when it loads after the composer opens

[#12769](https://github.com/macro-inc/macro/pull/12769), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A new event's composer read the person's time zone once, when it opened. If it opened before that zone was known, because the flag was still loading or the settings read hadn't answered yet, the event kept the device's zone for good. Now, once the zone is known, an untouched draft moves to it at the same moments and still counts as unchanged. A draft the person already edited, an existing event, and a failed read stay as they were.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx`
- `apps/web/src/features/calendar-time-zone/calendar-time-zone.test.tsx`
- `apps/web/src/features/calendar-time-zone/views/time-zone-prompt.test.tsx`

## Prior art

_not recorded_

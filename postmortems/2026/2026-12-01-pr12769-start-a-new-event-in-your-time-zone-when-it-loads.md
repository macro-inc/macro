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
source: enriched
---

# fix(calendar): start a new event in your time zone when it loads after the composer opens

[#12769](https://github.com/macro-inc/macro/pull/12769), merged 2026-12-01.

## Symptom

A new event could keep the device time zone when the person's preferred time zone
finished loading after compose opened.

## Root cause

The standalone composer read the preferred zone once during setup, when its flag or
settings query could still be pending.

## Fix

`apps/web/src/features/calendar/primitives/create-composer-late-time-zone.ts` applies
the loaded zone to untouched drafts while preserving their instants and clean state.
`views/composer/create-standalone-composer-setup.ts` enables this for new events.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx` covers
late zone resolution in the composer.
`apps/web/src/features/calendar-time-zone/calendar-time-zone.test.tsx` covers loading
the preference.

## Prior art

None found.

---
pr: 7820
title: "fix(calendar): only show the Now badge for real meetings"
date: 2026-10-09
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/queries/use-next-meeting-badge.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "apps/web/src/features/meetings/core/next-meeting-badge.test.ts"
  - "apps/web/src/features/meetings/core/next-meeting-badge.ts"
  - "apps/web/src/features/meetings/core/upcoming-calendar-events.test.ts"
  - "apps/web/src/features/meetings/core/upcoming-calendar-events.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.ts"
severity: user-facing
source: enriched
---

# fix(calendar): only show the Now badge for real meetings

[#7820](https://github.com/macro-inc/macro/pull/7820), merged 2026-10-09.

## Symptom

The Calendar rail showed Now or a countdown for timed entries that were not meetings.

## Root cause

`nextMeetingBadge` skipped all-day entries but treated any other agenda item as a meeting. The occurrence mapper did not carry free/busy transparency.

## Fix

`types.ts` preserves transparency, and `upcoming-calendar-events.ts` classifies meetings using type, busy status, attendance, and the call link. The badge skips items outside that classification.

## How it was found

_not recorded_

## Prevention

The added cases in `apps/web/src/features/meetings/core/next-meeting-badge.test.ts`, `apps/web/src/features/meetings/core/upcoming-calendar-events.test.ts`, and `apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts` cover classification, mapping, and badge output.

## Prior art

- [#5999](https://github.com/macro-inc/macro/pull/5999): Earlier propagation of event types for distinguishing status entries.

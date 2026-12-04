---
pr: 8429
title: "fix(calendar): join Google Meet with the connected account"
date: 2026-10-21
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/components/CalendarSearch.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/utils/conference-link.test.ts"
  - "apps/web/src/features/calendar/utils/conference-link.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): join Google Meet with the connected account

[#8429](https://github.com/macro-inc/macro/pull/8429), merged 2026-10-21.

## Symptom

A work-calendar Meet join could open using the user's personal account.

## Root cause

Calendar join actions used the stored conference URL without adding a hint for the occurrence's connected calendar account.

## Fix

`conference-link.ts` adds `conferenceJoinUrl` to set the account hint on Meet join actions. Calendar search, event details, and upcoming events use it with the displayed occurrence's email while preserving other query parameters.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/utils/conference-link.test.ts` checks hint replacement and parameter and provider handling. `apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts` covers selected account mapping.

## Prior art

None found.

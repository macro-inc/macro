---
pr: 6681
title: "fix(calendar): group Home reminders by delivery time"
date: 2026-09-21
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/calendar-entity.test.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(calendar): group Home reminders by delivery time

[#6681](https://github.com/macro-inc/macro/pull/6681), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A calendar reminder delivered on Friday can appear under “Last hour” in Home after a later calendar sync updates the event metadata. With notification-based server sorting disabled, GraphQL pages omit `notified_at`, so Home falls back to the recent metadata timestamp.

For calendar events without an explicit server notification timestamp, derive the timestamp from the latest undeleted reminder delivery or the REST reminder-delivery field. Explicit server timestamps, newer live notifications, and own-activity ordering retain precedence.

Reproduced on main 303d1c0 with a synthetic Friday event and a recent metadata sync, GraphQL/cache enabled, and notification sorting disabled. Before: Last hour. After: Last 7 days, with the same Friday date verified in the event details.

Validation: 40 affected tests pass, including six new cases (three failed before the fix), full web TypeScript check, `just check`, and recorded Chrome before/after validation. Clips are supplied in the local review bundle at the user's request; no video files are committed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/calendar-entity.test.ts`

## Prior art

_not recorded_

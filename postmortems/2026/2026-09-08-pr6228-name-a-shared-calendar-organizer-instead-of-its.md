---
pr: 6228
title: "fix(calendar): name a shared calendar organizer instead of its address"
date: 2026-09-08
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/composed/list-entity/calendar.test.tsx"
  - "apps/web/src/features/entity/composed/list-entity/calendar.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): name a shared calendar organizer instead of its address

[#6228](https://github.com/macro-inc/macro/pull/6228), merged 2026-09-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A calendar row shows its organizer as the Macro profile name when the address resolves to one, otherwise the name the source supplied, otherwise the email. The profile lookup returns the email itself for an address without a profile, so a shared calendar's organizer, a `c_…@group.calendar.google.com` address whose display name is the calendar's, rendered as the raw address in search and soup rows. The fallback no longer counts as a resolved profile, so those rows read `Macro Vacation`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/composed/list-entity/calendar.test.tsx`

## Prior art

_not recorded_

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
source: enriched
---

# fix(calendar): name a shared calendar organizer instead of its address

[#6228](https://github.com/macro-inc/macro/pull/6228), merged 2026-09-08.

## Symptom

Search and Soup rows could display a shared calendar's raw address instead of its provided organizer name.

## Root cause

The profile lookup used the email address as a fallback, and the calendar row treated that nonempty fallback as a resolved profile name.

## Fix

`calendar.tsx` treats a result equal to the email address as unresolved. It prefers a real profile name, then the organizer name from the event, then the address.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/entity/composed/list-entity/calendar.test.tsx` covers all three name sources.

## Prior art

None found.

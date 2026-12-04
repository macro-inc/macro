---
pr: 8152
title: "fix(calendar): keep the team OOO card anchored across refetches"
date: 2026-10-16
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): keep the team OOO card anchored across refetches

[#8152](https://github.com/macro-inc/macro/pull/8152), merged 2026-10-16.

## Symptom

An out-of-office card anchored to a team calendar sidebar row could jump to the calendar corner on refresh.

## Root cause

The `For` in `TeamOooUpcomingList` keyed by objects that were replaced on each refetch, so the anchor DOM disappeared.

## Fix

Use a `Key` list by occurrence ID in `apps/web/src/features/calendar-view/components/CalendarSidebar.tsx`. Refetched occurrences update their existing DOM anchors.

## How it was found

_not recorded_

## Prevention

Cover row reuse in `apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx`.

## Prior art

- [#8150](https://github.com/macro-inc/macro/pull/8150): introduced in-place refreshes that also replaced the anchor rows.

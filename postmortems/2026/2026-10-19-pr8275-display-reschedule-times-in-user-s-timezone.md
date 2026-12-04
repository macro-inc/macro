---
pr: 8275
title: "fix(scheduling): display reschedule times in user's timezone"
date: 2026-10-19
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/src/features/scheduling/components/reschedule-form.tsx"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.tsx"
severity: user-facing
source: enriched
---

# fix(scheduling): display reschedule times in user's timezone

[#8275](https://github.com/macro-inc/macro/pull/8275), merged 2026-10-19.

## Symptom

The reschedule form displayed available times in the host's timezone, leading a user to book the wrong time.

## Root cause

The booking receipt passed `scheduleTimeZone` into `RescheduleForm`, which used it for all displayed slots.

## Fix

Default the form's timezone to the browser setting and add a `TimeZoneInput` to change it. Format slots using the selected zone and remove the fixed prop from `booking-receipt-view.tsx`.

## How it was found

A user reported booking a late call after reading the reschedule times.

## Prevention

No new regression test added.

## Prior art

None found.

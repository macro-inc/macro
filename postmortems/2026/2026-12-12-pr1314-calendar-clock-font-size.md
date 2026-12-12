---
pr: 1314
title: "fix(calendar): inherit clock field text size"
date: 2026-12-12
area: "calendar"
crates:
  - "apps/web"
paths:
  - "apps/web/src/components/date-time-range/DesktopCalendarTime.tsx"
  - "apps/web/tests/functional/calendar-composer-times.spec.ts"
severity: user-facing
source: written
---

# fix(calendar): inherit clock field text size

[#1314](https://github.com/macro-inc/macro-internal/pull/1314).

## Symptom

Desktop planned-time clock inputs rendered at 15px beside 14px values.

## Root cause

The ambiguous Tailwind class `text-[inherit]` inherited text color, leaving the shared Input's `text-base` font size intact. The clock frame's `text-sm` did not override a size assigned directly to its input.

## Fix

Use `text-[length:inherit]` so the clock input inherits its frame's font size. Phone controls retain their normal text-base sizing.

## How it was found

A visual review reported the mismatch; local browser computed styles confirmed the input was 15px while its frame was 14px.

## Prevention

The existing calendar browser suite asserts computed font size and weight for desktop planned clock inputs and preserves phone control sizing.

## Prior art

- [#5239](https://github.com/macro-inc/macro/pull/5239): global root-font sizing affected desktop controls; preserve rem sizing and touch behavior.
- [#13819](https://github.com/macro-inc/macro/pull/13819): shared control defaults supplied unintended label typography.

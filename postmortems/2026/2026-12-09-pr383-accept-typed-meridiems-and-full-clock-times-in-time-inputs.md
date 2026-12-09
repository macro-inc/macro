---
pr: 383
title: "fix(calendar): accept typed meridiems and full clock times in time inputs"
date: 2026-12-09
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/date-time-range/DesktopCalendarTime.tsx"
  - "apps/web/src/components/date-time-range/create-time-input.ts"
  - "apps/web/src/components/date-time-range/mobile-clock-value.ts"
  - "apps/web/src/components/date-time-range/time-input.tsx"
  - "apps/web/src/components/date-time-range/time-input.test.tsx"
  - "apps/web/src/components/date-time-range/time-options.test.ts"
severity: user-facing
source: written
---

# fix(calendar): accept typed meridiems and full clock times in time inputs

[#383](https://github.com/macro-inc/macro-internal/pull/383).

## Symptom

Typing `3pm` into a calendar event's start time showed `3:00m` beside the `pm` label, and pressing Tab reverted the field to the previous start time. Multi-character 12-hour entries such as `3:30pm`, `11am`, `12pm`, `12am`, and `15:00` also broke while typing.

## Root cause

`DesktopCalendarTime` passed `complete = true` to `createTimeInput().input()` and immediately overwrote `event.currentTarget.value` with `editableClockValue(...).time` without setting a selection range, while `editableClockValue` stripped trailing `am`/`pm` markers into the right-hand label. Typing `3` expanded the input to `3:00` with the caret at the end, typing `p` stripped `p` back to `3:00`, and the next `m` landed as `3:00m`, which failed time parsing and dropped on blur. The same caret-less overwrite corrupted any second digit or colon typed after the first digit.

## Fix

Stop autocompleting and overwriting the input value while typing in `DesktopCalendarTime`, reopen the list when typing resumes after closing, and keep typed text verbatim in `editableClockValue` while showing the trailing meridiem label only for bare 12-hour numeric input. Remove the sticky `meridiem` workaround from `createTimeInput` and expose `resolved()` so preview and commit share one resolution path. Restore native value repair in `TimeInput` when inline completion equals the previously rendered text.

## How it was found

A dev walkthrough of creating an event and typing `3pm` followed by Tab in the start time field.

## Prevention

Added regression tests in `apps/web/src/components/date-time-range/time-input.test.tsx` covering `3pm`, `3 pm`, `3p`, `3PM`, `3:30pm`, `3:30 pm`, `11am`, `12pm`, `12am`, `15:00`, and `3` in both start and end fields from AM and PM initial values on Enter and Tab (including end moving with start on Tab, backspace edits, and Escape), plus pure unit tests for `editableClockValue` in `time-options.test.ts`.

## Prior art

- [#11964](https://github.com/macro-inc/macro/pull/11964): introduced `DesktopCalendarTime`, `createTimeInput`, and `editableClockValue` with the split meridiem display and input rewrite that caused this regression.

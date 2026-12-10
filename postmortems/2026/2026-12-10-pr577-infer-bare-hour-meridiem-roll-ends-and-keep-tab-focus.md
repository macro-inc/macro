---
pr: 577
title: "fix(calendar): infer bare-hour meridiem, roll ends and keep Tab focus"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/date-time-range/DesktopCalendarTime.tsx"
  - "apps/web/src/components/date-time-range/create-time-input.ts"
  - "apps/web/src/components/date-time-range/mobile-clock-value.ts"
  - "apps/web/src/components/date-time-range/time-input.test.tsx"
  - "apps/web/src/components/date-time-range/time-input.tsx"
  - "apps/web/src/components/date-time-range/time-options.test.ts"
  - "apps/web/src/components/date-time-range/time-options.ts"
  - "apps/web/src/features/calendar/components/composer/event-form-model.test.ts"
  - "apps/web/src/features/calendar/primitives/create-composer-when.ts"
  - "apps/web/src/features/property/editors/selectors/StartDueTimes.tsx"
  - "apps/web/tests/functional/calendar-composer-times.spec.ts"
  - "apps/web/tests/functional/calendar-composer-times/fixture.tsx"
  - "apps/web/tests/functional/calendar-composer-times/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): infer bare-hour meridiem, roll ends and keep Tab focus

[#577](https://github.com/macro-inc/macro-internal/pull/577).

## Symptom

Typing a bare hour (`3`, `9`, `12`) into an event start time always picked AM (`3:00 am`, `9:00 am`, `12:00 am` midnight) even on afternoon or daytime events. Typing an off-grid end time earlier than the start (such as `810p` after a `9:00 pm` start) kept the end on the same day with an invalid-range error instead of rolling to the next day. On desktop, typing a start time that brought a next-day end back to the same day and pressing `Tab` dropped focus to `document.body`.

## Root cause

1. `matchTypedTime` and `typedTimeOption` scanned `DAY_TIME_OPTIONS` from `00:00` without using the field's current time, so bare 12-hour entries always resolved to the morning candidate; off-grid end sorting also started from `start + 15min` instead of `start`.
2. `createComposerWhen.chooseTime` added `option.dayOffset` to the start date instead of calling `endValueFor`, and `typedTimeOption` hardcoded `dayOffset: 0` for off-grid entries, leaving off-grid end times before the start on the start's day.
3. `DesktopCalendarTime` waited until `onBlur` to commit, so pressing `Tab` selected the visible end-date button before `onBlur` committed the start time and unmounted that button from `ComposerDateGroup`.

## Fix

Pass the current field value into `matchTypedTime` and `typedTimeOption` so full-day lists keep the current half of the day for bare `1`–`11`, resolve bare `12` to noon from 6:00 am onward (midnight in early-morning hours), keep leading-zero two-digit hours (`03`, `09:00`) as 24-hour AM, and order off-grid end times from the list's start time with next-day `dayOffset`. Update `createComposerWhen.chooseTime` to use `endValueFor` within the 24-hour end window (and preserve the end date on multi-day spans). Commit on unmodified `Tab` during `keydown` in `DesktopCalendarTime` and `TimeInput` so sibling DOM changes settle before native `Tab` picks the next focus target.

## How it was found

A dev walkthrough exercising typed event times across desktop and phone composers after #383.

## Prevention

Added unit tests in `time-options.test.ts`, `time-input.test.tsx`, and `event-form-model.test.ts` (all verified failing before the fix) plus a Playwright functional suite in `apps/web/tests/functional/calendar-composer-times.spec.ts` covering desktop `Tab`/`Shift+Tab` focus, bare-hour meridiem inference, and phone off-grid end rollover.

## Prior art

- [#383](https://github.com/macro-inc/macro-internal/pull/383) `postmortems/2026/2026-12-09-pr383-accept-typed-meridiems-and-full-clock-times-in-time-inputs.md`: fixed typed meridiems and full clock times in `DesktopCalendarTime` and `createTimeInput`, exposing these follow-up gaps in bare-hour inference, off-grid end rollover, and `Tab` focus.
- [#11964](https://github.com/macro-inc/macro/pull/11964): introduced `DesktopCalendarTime`, `createTimeInput`, and `createComposerWhen.chooseTime`.

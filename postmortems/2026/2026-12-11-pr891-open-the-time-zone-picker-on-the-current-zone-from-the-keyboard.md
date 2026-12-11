---
pr: 891
title: "fix(calendar): open the time zone picker on the current zone from the keyboard"
date: 2026-12-11
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/timezone-select/TimezoneSelect.tsx"
  - "apps/web/tests/functional/calendar-composer-times.spec.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): open the time zone picker on the current zone from the keyboard

[#891](https://github.com/macro-inc/macro-internal/pull/891).

## Symptom

Opening the time zone picker (event editor, calendar settings, booking pages)
with a click highlighted the current zone and scrolled the list to it.
Opening it with Enter, Space or an arrow key from the focused trigger
highlighted nothing and left the list at the top, so the arrows started from
the first zone in the list.

## Root cause

Kobalte's combobox trigger opens only on a pointer press, through its own
`open(focusStrategy, "manual")`, which shows the whole list and sets the
focused key to the selected option. The picker's keyboard handler opened it by
setting its controlled `open` signal instead, which shows the popup without
that call, so no option was focused and nothing scrolled.

## Fix

The trigger's key handler calls Kobalte's `open(false, "manual")` through the
combobox context, the same call a pointer press makes, then moves focus to the
search box as before. Since that makes the current zone the natural Enter
target, the picker also disallows an empty selection, so Enter (or a click) on
the current zone keeps it and closes the list instead of toggling it off and
leaving the list open, and it doesn't report an unchanged zone as a change.

## How it was found

A keyboard walk of the event editor's time zone field during calendar polish.

## Prevention

`apps/web/tests/functional/calendar-composer-times.spec.ts` picks a zone, then
opens the event editor's real time zone control with Enter, Space, ArrowDown
and ArrowUp and checks that the picked zone is highlighted, inside the visible
list, and that the arrows move on from it, and that Enter on it keeps it and
closes the list. Both fail without the fix.

## Prior art

- [#879](https://github.com/macro-inc/macro-internal/pull/879): the same
  picker; Kobalte leaves the list's focused key unset after an input change,
  so the picker sets it for a typed search, and leaves the open highlight to
  Kobalte.
- [#403](https://github.com/macro-inc/macro-internal/pull/403): the shared
  `createTopRowHighlight` sets the focused key itself, because Kobalte does not
  outside its own paths.

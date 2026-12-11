---
pr: 879
title: "fix(calendar): highlight the first match as you type in the time zone picker"
date: 2026-12-11
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/timezone-select/TimezoneListbox.tsx"
  - "apps/web/src/components/timezone-select/TimezoneSelect.tsx"
  - "apps/web/tests/functional/calendar-composer-times.spec.ts"
  - "apps/web/tests/functional/calendar-composer-times/fixture.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): highlight the first match as you type in the time zone picker

[#879](https://github.com/macro-inc/macro-internal/pull/879).

## Symptom

In the time zone picker (event editor, calendar settings, booking pages),
typing a zone such as "Tokyo" filtered the list to that match but left nothing
highlighted, so Enter did nothing until the person pressed the down arrow.

## Root cause

Kobalte's combobox filters its collection while writing the input value, then
calls `onInputChange` and clears the list's focused key. Nothing set the
focused key again, so Enter had no option to select. The picker relied on
Kobalte to highlight a match, which it never does after an input change.

## Fix

The listbox sets Kobalte's focused key to the first filtered option on a
microtask after each change to the filtered items, so it lands after Kobalte's
clear. It skips an empty query or a closed list, so opening still leaves the
highlight to Kobalte and clearing the query leaves nothing highlighted. The
picker also filters with the trimmed query, the rule its "no matching" message
already used, so a trailing space (which phone keyboards add after a word)
still matches.

## How it was found

A keyboard walk of the event editor's time zone field during calendar polish.

## Prevention

`apps/web/tests/functional/calendar-composer-times.spec.ts` drives the event
editor's real time zone control: typing highlights the first match, Enter
picks it, the arrows move the highlight, and Escape closes without a change
and returns to the trigger, and a query with a trailing space still matches.
These fail without the fix.

## Prior art

- [#403](https://github.com/macro-inc/macro-internal/pull/403): the shared
  `createTopRowHighlight` re-highlights the first row when rows change; it
  sets the key synchronously, so Kobalte's clear after an input change would
  wipe it here.
- [#488](https://github.com/macro-inc/macro/pull/488)
  `postmortems/2025/2025-12-08-pr488-auto-focus-first-item-in-recipient-selector-when.md`:
  Kobalte does not re-highlight by itself after an input change; the caller
  must.
- `RecipientSelector` defers its first highlight past `onInputChange` with a
  microtask for the same reason.

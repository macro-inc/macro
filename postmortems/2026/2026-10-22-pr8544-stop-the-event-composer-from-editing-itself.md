---
pr: 8544
title: "fix(calendar): stop the event composer from editing itself"
date: 2026-10-22
area: "calendar"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): stop the event composer from editing itself

[#8544](https://github.com/macro-inc/macro/pull/8544), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Picking **Macro call** on a calendar event an agent drafted crashed the app. The
Macro call isn't the cause: any edit in the event form (the agent's draft
screen and the calendar's own composer) starts an edit loop that ends in
`RangeError: Maximum call stack size exceeded`. In a test with the real form,
one click on "Macro call" produced ~25,000 edits before the stack overflowed;
typing a single title character produced ~7,000.

Regressed in #7461, which made the conferencing option list depend on the
calendar's conference provider.

## Fix

```
edit ─► controller writes a new state object
          └─► provider accessor rereads state ─► options memo returns a new array
                └─► Kobalte Select re-asserts its selection ─► onChange(same value)
                      └─► setField('conference', same) ─► new state object ─► …
```

Two independent breaks in that cycle:

- The pill reads `provider` and `canKeepExisting` through their own memos, so
  the option list keeps its identity while its contents do and the Select is
  never told its options changed.
- `setField` writes nothing when the resulting state is identical, as
  `setReminderMinutes` already does for reminders.

Either one stops the loop; both keep the next churning prop from reopening it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/composer/EventForm.test.tsx`
- `apps/web/src/features/calendar/components/composer/EventPropertyPills.test.tsx`

## Prior art

_not recorded_

---
pr: 8676
title: "fix(calendar): dim the locked all-day switch and explain the read-only repeats pill"
date: 2026-10-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/ToggleSwitch.docs.tsx"
  - "apps/web/src/components/ui/components/ToggleSwitch.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/scheduling/components/event-types-panel.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): dim the locked all-day switch and explain the read-only repeats pill

[#8676](https://github.com/macro-inc/macro/pull/8676), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

Two leftovers from #8654, found in its post-merge review (it merged while CodeRabbit was rate-limited). For a guest without modify rights or on a snapshot, the date and time pills dim but the All day switch beside them stayed at full strength: the `@ui` `ToggleSwitch` had no disabled look. And while a recurring edit targets This event, the Repeats pill opened a list of disabled options with no reason, on desktop or phone.

## Fix

- **`ToggleSwitch` owns a disabled look.** Its root gets `data-disabled:opacity-50 data-disabled:cursor-not-allowed`, the pair the `@ui` Checkbox already uses, so the switch and its label dim whenever it is disabled. The gallery page gains a Disabled demo. In the composer, the All day switch now dims with the locked date and time pills.
- **Repeats under This event says why.** `EventComposerRecurrencePill` takes a `readOnlyReason` and a `describedBy`. Its own trigger carries the tooltip (always wrapped, so the reason coming and going never re-parents the trigger) and `aria-describedby` points to a line placed right under the pill row: `The repeat rule applies to all events. Choose All events to change it.`, worded like #8644's Guest permissions line. Touch devices show the line. `LockedField`'s focusable wrapper stays for real locks only, so keyboard focus goes straight from Calendar to Repeats with no extra tab stop. A lock still takes precedence. The pill keeps opening its read-only list.
- **Booking links dim only a paused link's text.** In `scheduling/components/event-types-panel.tsx` a paused link dimmed its whole row, so a disabled switch inside it would have dropped to 25%. The dim now sits on the link's title and actions, and the switch shows its own state.
- `docs/agent-guide/calendar.md` covers both.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/composer/EventForm.test.tsx`

## Prior art

_not recorded_

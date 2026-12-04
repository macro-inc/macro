---
pr: 7337
title: "fix(calendar): send only changed fields when updating reminders"
date: 2026-10-02
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(calendar): send only changed fields when updating reminders

[#7337](https://github.com/macro-inc/macro/pull/7337), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Changing a reminder also resent unchanged event fields to Google, including the displayed occurrence's start/end times. With “All events,” those values were applied to the series master. Reminder-only saves should not attempt to edit the series schedule or other event content, especially on invitations owned by another organizer.

Only include fields that changed: reminder-only saves now send just `reminders`, with calendar/scope identifiers. Compare times at the editor's minute precision so hidden seconds and timestamp formatting do not trigger an unintended update. Preserve untouched Macro call content, skip empty patches, and retain intentional rescheduling, all-day changes, text edits, and field clearing.

The user's follow-up payload exposed another unintended field: `recurrenceLines` was still included when clearing reminders. The form regenerated untouched recurrence rules, dropping `WKST`/`INTERVAL=1`, reordering weekdays, or changing `UNTIL` precision. Preserve the original rule when the editable recurrence config and all-day mode are unchanged. Real recurrence edits, removals, date-dependent presets, and all-day `UNTIL` conversion still work. Three new all-series regression cases reproduced the extra recurrence field before this fix.

Validation:
- All 365 calendar tests passed, covering both scopes, timed/all-day values, invited Google Meet and Macro-call events, intentional text changes/clearing, recurrence preservation and edits, external value replacement, and unchanged saves.
- `just check` passed; full frontend TypeScript check passed with a 12 GB Node heap.
- Isolated Chromium test exercised the real event form for an invited Google Meet event with `WKST` and `INTERVAL=1` in its original rule, in both scopes. The simulated provider rejected any field other than `reminders`; clearing reminders and changing them from 10 to 5 minutes both succeeded. No live Google event was modified.
- Updated the calendar agent guide with the verification flow.

The unintended recurrence update in the supplied payload is reproduced and covered. The live Google save still needs a retest on the updated preview; simulated provider acceptance does not prove live acceptance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts`
- `apps/web/src/features/calendar/hooks/use-event-editor.test.ts`

## Prior art

_not recorded_

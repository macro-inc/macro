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
source: enriched
---

# fix(calendar): send only changed fields when updating reminders

[#7337](https://github.com/macro-inc/macro/pull/7337), merged 2026-10-02.

## Symptom

Changing a reminder could change a recurring series's times or rewrite its recurrence rule.

## Root cause

The editor resent unchanged occurrence fields and regenerated recurrence lines even during reminder-only edits.

## Fix

Send only changed fields from `use-event-editor.ts` and compare times at the editor's minute precision. Preserve the original recurrence lines in `event-form-model.ts` when recurrence and all-day settings are unchanged.

## How it was found

A follow-up payload showed that clearing reminders still sent recurrence lines.

## Prevention

`apps/web/src/features/calendar/hooks/use-event-editor.test.ts` and `components/composer/create-calendar-event-form-controller.test.ts` cover reminder-only saves, reverted recurrence edits, and deliberate recurrence changes.

## Prior art

None found.

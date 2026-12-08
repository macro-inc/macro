---
pr: 8627
title: "fix(calendar): hide Edit on snapshot copies and drop refused detail edits"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.test.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.description.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.ts"
  - "apps/web/src/features/calendar/utils/event-interaction.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): hide Edit on snapshot copies and drop refused detail edits

[#8627](https://github.com/macro-inc/macro/pull/8627), merged 2026-10-23.

## Symptom

Calendar snapshot copies showed Edit even though saving was refused. The composer then prompted to discard edits it could no longer save.

## Root cause

Snapshot capabilities did not trigger the guest-only lock condition. When the lock arrived after refusal, fields remounted without clearing the form's pending details.

## Fix

Exclude snapshots from `canEditCalendarEvent` and use it for event detail actions. Reset refused details through the form controller and keep the description editor consistent when the lock changes.

## How it was found

A reported calendar copy opened for editing and returned an organizer-only error on save.

## Prevention

Add tests in `SelectedEventDetails.test.tsx`, `EventForm.description.test.tsx`, `create-calendar-event-form-controller.test.ts`, and `use-event-editor.test.ts`.

## Prior art

- [#8557](https://github.com/macro-inc/macro/pull/8557): Introduced restrictions on editing shared event details and handling refused guest edits.

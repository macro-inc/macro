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
source: enriched
---

# fix(calendar): dim the locked all-day switch and explain the read-only repeats pill

[#8676](https://github.com/macro-inc/macro/pull/8676), merged 2026-10-24.

## Symptom

A locked calendar form could show its All day switch at full strength. Its read-only
Repeats menu did not explain why options were disabled when editing one occurrence.

## Root cause

The shared `ToggleSwitch` lacked disabled styling, and `EventComposerRecurrencePill` had
no text describing the recurring edit scope restriction.

## Fix

`apps/web/src/components/ui/components/ToggleSwitch.tsx` styles disabled controls. The
calendar composer adds a tooltip and accessible description for the read-only recurrence
rule, including inline text on touch devices. The booking links panel limits its paused
treatment to the row text.

## How it was found

The issues were found in a post-merge review of the locked composer changes.

## Prevention

`apps/web/src/features/calendar/components/composer/EventForm.test.tsx` adds coverage
for the locked and scope-limited composer controls.

## Prior art

- [#8654](https://github.com/macro-inc/macro/pull/8654): Introduces the locked composer pill treatment.
- [#8644](https://github.com/macro-inc/macro/pull/8644): Adds the comparable guest-permissions explanation.

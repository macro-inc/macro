---
pr: 6422
title: "fix(calendar): style recurring event scope radios with a design-system RadioGroup"
date: 2026-09-15
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/RadioGroup.docs.tsx"
  - "apps/web/src/components/ui/components/RadioGroup.test.tsx"
  - "apps/web/src/components/ui/components/RadioGroup.tsx"
  - "apps/web/src/components/ui/index.ts"
  - "apps/web/src/features/block-calendar/components/EventRsvpScopeDialog.tsx"
  - "apps/web/src/features/block-calendar/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): style recurring event scope radios with a design-system RadioGroup

[#6422](https://github.com/macro-inc/macro/pull/6422), merged 2026-09-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The "This event / All events" scope pickers on recurring calendar events were rendering raw native `<input type="radio">` controls, which look nothing like the rest of the app.

There was no radio primitive in `@ui` — the styled circular-radio markup was hand-inlined in a few calendar spots (`RecurrenceBuilder`, the mobile branch of the RSVP dialog) and skipped everywhere else, which is how these three selectors ended up native. This adds a `RadioGroup` to the design system, built the same way as `Checkbox`: a thin Kobalte wrapper composed from slots, styled with semantic tokens (`bg-surface` / `border-edge`, accent dot and focus ring). It ships with a `.docs.tsx` gallery page and `.test.tsx` coverage like the other primitives.

The three recurring-event scope selectors now use it:
- the delete dialog (`SelectedEventDetails`) — This event / This and following / All events, vertical
- the edit composer footer (`EventForm`) — This event / All events, compact horizontal
- the RSVP scope dialog desktop branch (`EventRsvpScopeDialog`)

The RSVP dialog's mobile branch was already a bespoke full-width drawer design with a check-icon indicator; I left it as-is (its Kobalte import is now aliased to disambiguate from the new `@ui` export) rather than force it into the standard primitive, since the mobile row layout is intentionally different.

Not verified in a live browser: the automated browser could not reach this worktree's dev server, so this was checked via type-check, biome, and unit tests (including the gallery registry validation and new RadioGroup tests). The visual result matches the circular-radio pattern already shipping in `RecurrenceBuilder`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/ui/components/RadioGroup.test.tsx`

## Prior art

_not recorded_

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
source: enriched
---

# fix(calendar): style recurring event scope radios with a design-system RadioGroup

[#6422](https://github.com/macro-inc/macro/pull/6422), merged 2026-09-15.

## Symptom

The recurring calendar event scope controls used native radio styling in three dialogs or forms.

## Root cause

The design system had no reusable radio group, so these scope selectors used raw radio inputs.

## Fix

Add a slot-based `RadioGroup` with shared colors and focus styling. Use it for recurring delete and edit scopes and the desktop RSVP scope.

## How it was found

_not recorded_

## Prevention

Added interaction and rendering coverage in `apps/web/src/components/ui/components/RadioGroup.test.tsx`.

## Prior art

None found.

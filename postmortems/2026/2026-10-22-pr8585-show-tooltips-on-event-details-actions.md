---
pr: 8585
title: "fix(calendar): show tooltips on event details actions"
date: 2026-10-22
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar/components/EventRsvpScopeDialog.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): show tooltips on event details actions

[#8585](https://github.com/macro-inc/macro/pull/8585), merged 2026-10-22.

## Symptom

The desktop event details action buttons and the recurring RSVP close button lacked hover tooltips.

## Root cause

The action buttons supplied only `aria-label`, which gives an accessible name but does not request a shared Button tooltip.

## Fix

`SelectedEventDetails.tsx` passes `label` for the action icons and supplies an explicit tooltip for the popover close control. `EventRsvpScopeDialog.tsx` adds the Close RSVP accessible label and tooltip.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

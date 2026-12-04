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
source: backfilled
---

# fix(calendar): show tooltips on event details actions

[#8585](https://github.com/macro-inc/macro/pull/8585), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The event details header buttons (Copy event, Download .ics, Forward by email, Edit event, Delete event) passed only `aria-label`, so the `@ui` Button drew no tooltip, unlike Copy guest emails, Email guests and Add guests in the guests row below them. They now pass `label`, which keeps the same accessible name and adds the tooltip on desktop; touch devices still show no tooltips, so the phone drawer only changes in code.

The close buttons are the exception: Kobalte's `Popover.CloseButton`/`Dialog.CloseButton` and corvu's `Close` inject their own `aria-label` ("Dismiss"/"close"), which Button prefers over `label`, so the popover's close keeps its `aria-label` and adds a matching `tooltip`, and the phone drawer's close is unchanged. The recurring RSVP dialog's desktop close had only Kobalte's "Dismiss" and no tooltip; it now reads "Close RSVP", like its phone sheet. Everything else in the details (RSVP row, delete dialog, call link, guest editor) already had text or a `label`. The calendar agent guide notes the tooltips.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

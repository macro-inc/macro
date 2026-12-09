---
pr: 8644
title: "fix(calendar): invite a recurring event's series by default and explain locked guest permissions"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/EventGuests.test.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/EventGuestPolicyRow.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): invite a recurring event's series by default and explain locked guest permissions

[#8644](https://github.com/macro-inc/macro/pull/8644), merged 2026-10-23.

## Symptom

Adding a guest from recurring event details defaulted to one occurrence, while the composer defaulted to the series. The editor also gave no reason for locked guest permissions.

## Root cause

The details invite form initialized scope to `this_event`, and the permission row did not render explanatory text when editing one occurrence.

## Fix

Initialize `InviteGuestsForm` to all events and keep single-occurrence scope selectable. Pass a disabled reason from `EventForm` and expose it as the permission group's accessible description.

## How it was found

_not recorded_

## Prevention

Update `EventGuests.test.tsx` for the recurring invite default and `EventForm.test.tsx` for the locked permission explanation.

## Prior art

None found.

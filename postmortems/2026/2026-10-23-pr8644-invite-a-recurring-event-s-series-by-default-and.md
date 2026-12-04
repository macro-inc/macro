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
source: backfilled
---

# fix(calendar): invite a recurring event's series by default and explain locked guest permissions

[#8644](https://github.com/macro-inc/macro/pull/8644), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

On a recurring event, the Add guests editor in event details opened on `This event`, while the composer's recurring edits open on `All events`. A guest adding someone from details invited them to one occurrence unless they noticed the scope, and the same guest editing from the composer got the whole series. In the composer, choosing `This event` also disabled the Guest permissions row without saying why. Both were found in the persona walkthrough on dev on October 23.

## Fix

- **One default, the composer's.** `InviteGuestsForm` (`features/calendar-view/components/EventGuests.tsx`) starts on `All events`, matching `EventForm`'s recurring edit scope, which has defaulted to the whole series for a long time. `This event` stays one tap away, on desktop and in the phone sheet.
- **Say why Guest permissions are locked.** While a recurring edit targets `This event`, `EventGuestPolicyRow` shows `Guest permissions apply to all events. Choose All events to change them.` after the switches and links it to the group as its description. It is shown as text rather than a tooltip because touch devices show no tooltips, the same reason the locked-details line sits under the pills.
- `docs/agent-guide/calendar.md` states both.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/EventGuests.test.tsx`
- `apps/web/src/features/calendar/components/composer/EventForm.test.tsx`

## Prior art

_not recorded_

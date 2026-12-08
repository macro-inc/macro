---
pr: 8633
title: "fix(calendar): offer guest emails and notices only when others are invited"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/EventGuests.test.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.test.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): offer guest emails and notices only when others are invited

[#8633](https://github.com/macro-inc/macro/pull/8633), merged 2026-10-23.

## Symptom

The event details could offer Copy Guest Emails when the viewer was the only guest. The delete prompt could also promise notification of guests even when nobody else was invited.

## Root cause

`EventGuests.tsx` did not apply the other-guest condition to Copy Guest Emails, and `SelectedEventDetails.tsx` did not base the delete notice on eligible recipients.

## Fix

Copy follows the existing Email Guests condition. The delete dialog checks `eventEmailRecipients` and includes the notification notice only when another guest is on the event.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/components/EventGuests.test.tsx` and `apps/web/src/features/calendar-view/components/SelectedEventDetails.test.tsx` cover the copy control and delete notice.

## Prior art

None found.

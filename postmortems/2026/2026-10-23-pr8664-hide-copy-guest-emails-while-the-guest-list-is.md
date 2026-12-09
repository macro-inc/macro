---
pr: 8664
title: "fix(calendar): hide Copy guest emails while the guest list is hidden"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/EventGuests.test.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): hide Copy guest emails while the guest list is hidden

[#8664](https://github.com/macro-inc/macro/pull/8664), merged 2026-10-23.

## Symptom

Copy guest emails could offer to copy an incomplete event guest list when the organizer hid the list.

## Root cause

`EventGuestActions` checked whether another guest was present without checking whether the event exposed the full guest list.

## Fix

Gate the copy action in `EventGuests.tsx` on guest-list visibility as well as the available addresses. Hidden lists do not expose the action.

## How it was found

_not recorded_

## Prevention

Added coverage in `EventGuests.test.tsx`.

## Prior art

- [#8633](https://github.com/macro-inc/macro/pull/8633): Hid guest actions when the viewer was the only guest in the returned list.

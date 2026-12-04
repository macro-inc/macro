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
source: backfilled
---

# fix(calendar): hide Copy guest emails while the guest list is hidden

[#8664](https://github.com/macro-inc/macro/pull/8664), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

When the organizer hides the guest list, Google gives a guest's copy only the guests the viewer may see, so Copy guest emails in event details would copy an incomplete list as if it were everyone's. #8633 already hides it when the viewer is the only one listed, which is what dev showed on October 23. A copy that also lists the organizer would still have offered it. Gab decided, by parity with Email guests hiding itself when there is nobody else to write to, to hide Copy guest emails while the guest list is hidden.

## Fix

- `EventGuestActions` (`features/calendar-view/components/EventGuests.tsx`) hides Copy guest emails while `guestListHidden` holds (a guest on their own copy whose organizer turned See guest list off; from #8643). It applies on the desktop popover and the phone drawer, which share the component.
- Email guests keeps its own rule: it shows whenever the copy lists someone besides the viewer, so a guest can still write to an organizer the copy lists.
- `docs/agent-guide/calendar.md` says so.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/EventGuests.test.tsx`

## Prior art

_not recorded_

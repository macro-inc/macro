---
pr: 8460
title: "fix(calendar): keep RSVP saving feedback inside the footer"
date: 2026-10-21
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/EventRsvpSection.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep RSVP saving feedback inside the footer

[#8460](https://github.com/macro-inc/macro/pull/8460), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Saving an event RSVP adds an unpadded “Saving response…” strip below the footer, changing the card's height.

## Fix

- Show a small spinner beside “Going?” with an accessible saving status and reserved space so the controls stay in place.
- Keep errors inside the padded footer, with the existing response buttons available for retry.
- Document the feedback in the calendar guide.

Desktop and phone component previews with synthetic data:

| Desktop | Phone |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

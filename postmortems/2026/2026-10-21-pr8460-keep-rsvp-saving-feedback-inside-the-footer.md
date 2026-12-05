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
source: enriched
---

# fix(calendar): keep RSVP saving feedback inside the footer

[#8460](https://github.com/macro-inc/macro/pull/8460), merged 2026-10-21.

## Symptom

Saving a calendar RSVP added a strip below the card footer and shifted the controls.

## Root cause

`EventRsvpSection` rendered pending feedback outside the padded footer.

## Fix

`EventRsvpSection.tsx` reserves space for a spinner beside the question and exposes the saving text to assistive technology. Errors stay in the footer with the response buttons.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

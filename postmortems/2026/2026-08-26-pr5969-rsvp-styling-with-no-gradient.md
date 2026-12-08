---
pr: 5969
title: "fix(calendar): rsvp styling with no gradient"
date: 2026-08-26
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/calendar.css"
severity: user-facing
source: enriched
---

# fix(calendar): rsvp styling with no gradient

[#5969](https://github.com/macro-inc/macro/pull/5969), merged 2026-08-26.

## Symptom

Calendar RSVP styling blended into the surface through a gradient.

## Root cause

`calendar.css` used a gradient with a transparent stop for the affected RSVP event style.

## Fix

The new style uses a flat mix of event calendar color and transparency. The event background token changes to `--color-surface`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5937](https://github.com/macro-inc/macro/pull/5937): Adjusted RSVP styling for accepted calendar events.

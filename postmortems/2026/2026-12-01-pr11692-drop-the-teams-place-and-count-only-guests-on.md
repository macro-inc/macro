---
pr: 11692
title: "fix(calendar): drop the Teams place and count only guests on replace"
date: 2026-12-01
area: "calendar"
crates:
  - "email_api_client"
  - "web"
paths:
  - "apps/web/src/features/calendar/components/EventReplacementDialog.tsx"
  - "crates/email_api_client/src/outbound/outlook/calendar/replacement.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/replacement/test.rs"
severity: user-facing
source: enriched
---

# fix(calendar): drop the Teams place and count only guests on replace

[#11692](https://github.com/macro-inc/macro/pull/11692), merged 2026-12-01.

## Symptom

Removing Teams from an Outlook meeting could leave a stale Teams location. The confirmation could also count the organizer as a guest.

## Root cause

The replacement only removed a location matching the join URL, and the guest count included the organizer attendee row.

## Fix

`replacement.rs` removes the exact Outlook-generated Teams location when dropping Teams. `EventReplacementDialog.tsx` uses the guest-only count and pluralizes the confirmation.

## How it was found

_not recorded_

## Prevention

`outlook/calendar/replacement/test.rs` covers generated Teams locations and retained custom locations.

## Prior art

None found.

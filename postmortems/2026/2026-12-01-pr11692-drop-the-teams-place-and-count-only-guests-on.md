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
source: backfilled
---

# fix(calendar): drop the Teams place and count only guests on replace

[#11692](https://github.com/macro-inc/macro/pull/11692), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Replacing an Outlook event to drop Teams kept the location Outlook gives a Teams meeting ("Microsoft Teams Meeting"), so the new event named a meeting place that no longer exists; a replacement that removes Teams now clears a `location` (and `locations` entry) whose `displayName` or `uniqueId` is exactly Outlook's "Microsoft Teams Meeting", as it already cleared one equal to the join link. A place the person typed that merely mentions Teams ("Room 4A / Microsoft Teams") stays, and so does a replacement that keeps Teams. Outlook localizes that label in other mailbox languages; those labels are left in place rather than guessed, the same as any typed place. The confirmation also said "sent to 2 guest(s)" for one guest, because the count included the organizer's own attendee row that Macro writes on Outlook events; the preview now counts the attendees but the organizer, and the line uses the app's `plural` copy ("1 guest", "2 guests").

| One guest | Three guests |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 9621
title: "fix(calendar): stop an unmapped mailbox zone blocking Outlook discovery"
date: 2026-11-05
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/CLDR-LICENSE.txt"
  - "crates/email_api_client/src/outbound/outlook/calendar/test.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/mutations.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/zones.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): stop an unmapped mailbox zone blocking Outlook discovery

[#9621](https://github.com/macro-inc/macro/pull/9621), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Outlook calendar discovery reads the mailbox's `mailboxSettings.timeZone` and maps it to IANA through the CLDR Windows-zone table. When the table had no mapping, discovery failed for the whole account with the generic `Microsoft returned an invalid calendar response`. The account listed no calendars, none of them synced, and nothing logged the value. Graph accepts Windows or IANA names there. So an unmappable value can be a Windows zone newer than the table, an IANA name newer than chrono-tz's database, an empty string, or an alias such as `tzone://Microsoft/Custom`, which Graph uses for custom zones on events.

The table was CLDR 48. CLDR 49 (October 2026) adds `British Columbia Standard Time`, `Alberta Standard Time` and `Manitoba Standard Time`, which Windows added as those provinces moved to permanent time. A mailbox set to one of them fails discovery today. Production Graph spans from the last day show no account failing this way yet.

Those three stay unmapped for now. Their IANA zones (`America/Vancouver`, `America/Edmonton`, `America/Winnipeg`) need 2026 rules that chrono-tz's bundled tzdata (2025b) lacks. Outlook writes send Graph local times computed with chrono-tz, so mapping them would move an event edited from Macro by an hour on every attendee's calendar. Today such an event falls back to UTC and moves correctly.

## Fix

The precedent is how Macro treats a Google calendar zone it cannot use: discovery never fails, and readers treat the zone as unknown. `list_calendars` stores Google's zone unchecked, or none when Google omits it. Readers then handle a missing or unusable zone this way:

- reminders and automatic declines anchor all-day dates at UTC (`anchor_time_zone`, `COALESCE(time_zone, 'UTC')`)
- team availability reports `MissingTimeZone` or `InvalidTimeZone` instead of placing all-day events
- the agent prompt states UTC

An Outlook calendar cannot keep the raw name: the automatic-decline query runs `AT TIME ZONE` on it, and Postgres rejects a Windows name. It therefore stores no zone, which every reader already handles as above. Storing UTC instead would make team availability place a member's all-day events at UTC midnight and report them as complete.

This matches #9573's event path, which falls back rather than failing. It does not fall back to `workingHours.timeZone`. That is a separate setting (Graph's own example response shows the two differing), and a custom zone there is a `customTimeZone` with no IANA name.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

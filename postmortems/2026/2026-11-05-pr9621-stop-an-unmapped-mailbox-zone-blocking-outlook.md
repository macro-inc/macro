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
source: enriched
---

# fix(calendar): stop an unmapped mailbox zone blocking Outlook discovery

[#9621](https://github.com/macro-inc/macro/pull/9621), merged 2026-11-05.

## Symptom

Outlook discovery could return an invalid calendar response and sync no calendars when the mailbox had an unmapped time zone.

## Root cause

The Graph calendar reader treated Windows-to-IANA mapping failure as fatal for discovery.

## Fix

`outlook/calendar.rs` returns calendars with no zone and includes the unmapped setting for diagnostics. The Outlook sync logs that setting and continues discovery, and the zone table is refreshed for supported mappings.

## How it was found

_not recorded_

## Prevention

The calendar, mutation, and sync tests under `crates/email_api_client/src/outbound/outlook/calendar/` update coverage for zone handling and discovery.

## Prior art

- [#9573](https://github.com/macro-inc/macro/pull/9573): Earlier fallback that kept an unreadable Outlook event from stopping sync.

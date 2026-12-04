---
pr: 11206
title: "fix(calendar): refresh each inbox once per Outlook relay batch"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
paths:
  - ".sqlx/query-95ee46b63e63ae4e37f910c12e2828d39b52ee77d480a2d92d873a1b4912bc21.json"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/calendar_events/src/domain/outlook/test.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "services/calendar_service/AGENTS.md"
severity: user-facing
source: backfilled
---

# fix(calendar): refresh each inbox once per Outlook relay batch

[#11206](https://github.com/macro-inc/macro/pull/11206), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The Outlook projection relay publishes each committed event revision on its own, and after each one it sends a connection-gateway refresh to every open client of the event's owner, and to their teammates. Every refresh makes those clients refetch their calendars. A first import or a bulk change writes one revision per event, so on the dev environment, turning one Outlook calendar off and on sent 126 refreshes in about 50 seconds. Google's sync sends one refresh per account sync run.

## Fix

```
before: claim 1 revision ─ publish ─ refresh inbox ─ complete ─ claim the next at once
after:  claim up to 100 ─┬ publish each (concurrently, own span)
                         ├ refresh each inbox the published ones changed, once
                         └ complete each published one, one row per transaction
        fewer than 100 claimed → everything due was taken → wait for the next 2 s poll
```

The relay always drained faster than the sync writes, so a batch alone would still hold one revision. The round therefore reports more work only when its batch was full. Otherwise the loop's existing two-second idle poll applies, and whatever arrives meanwhile shares one refresh per inbox.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

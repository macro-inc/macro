---
pr: 11259
title: "fix(calendar): let the projection relay alone refresh an Outlook copy's viewers"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/copy_writes.rs"
  - "crates/calendar_events/src/domain/mutations/replacement.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "services/calendar_service/AGENTS.md"
  - "services/calendar_service/src/config.rs"
  - "services/calendar_service/src/config/test.rs"
  - "services/calendar_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): let the projection relay alone refresh an Outlook copy's viewers

[#11259](https://github.com/macro-inc/macro/pull/11259), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

An edit made in Macro to an Outlook event refreshed the inbox's open viewers, the owner and their teammates, twice. The mutation path sent a `refresh_calendar` right after the write. The projection relay sent another a relay round later (one to two seconds on dev), when it published the `calendar_projection_outbox` row that the same write queued. Each refresh makes every open view of that calendar refetch.

By `calendar_events`' contract, the relay is how an Outlook change reaches viewers, whatever wrote it. The Outlook sync already relies on it alone; the mutation path was the exception.

## Fix

```
before   edit ──► persist ──► refresh (mutation)
                     └──► outbox row ──► relay ──► refresh (relay)

after    edit ──► persist ──► outbox row ──► relay ──► refresh
```

Event rows are keyed by owner, inbox and iCalendar UID, and their sources all come through that inbox. So an Outlook echo always lands on an Outlook-canonical row, and the row's trigger queues an outbox row on every insert, update and delete. A retirement either deletes the row or rewrites it from the next-best source, so it queues one too.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

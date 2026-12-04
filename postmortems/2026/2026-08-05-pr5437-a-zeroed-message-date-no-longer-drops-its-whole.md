---
pr: 5437
title: "fix(search): a zeroed message date no longer drops its whole email thread"
date: 2026-08-05
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
paths:
  - "crates/opensearch_client/src/date_format.rs"
  - "crates/opensearch_client/src/date_format/test.rs"
  - "services/search_processing_service/src/process/email/upsert.rs"
severity: user-facing
source: backfilled
---

# fix(search): a zeroed message date no longer drops its whole email thread

[#5437](https://github.com/macro-inc/macro/pull/5437), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`email.thread_backfilled` events are failing on prod and getting dropped after their retries:

```
error: validation failed: timestamp 0 appears to be in seconds (before year 2000)
event_type: email.thread_backfilled
attempts: 3 → dropping email event after processing retries were exhausted
```

Not the seconds/millis issue the message suggests — `0` is a *missing* date, and `EpochMillis::new` formats every sub-year-2000 value with that same wording. One message with `internal_date_ts` at or before the epoch fails the batch, so every message in its thread goes unindexed. Prod has ~11.7k messages dated before 2000 (3.4k exactly at epoch 0), and a single bad row in a 42.9k-message inbox is enough to lose a thread.

Email timestamps now take the value only when it's plausible (`EpochMillis::plausible`); `updated_at_millis` already fell back to now for the absent case. Also split the error text so a zero/negative value reads as missing rather than mis-united.

Recovering already-dropped threads needs a backfill re-emit for affected links after deploy — those events are gone from the topic. The same one-bad-row-fails-the-batch shape exists on the call, chat, project and channel paths; left alone to keep this scoped to what's actively dropping data.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

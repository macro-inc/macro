---
pr: 7961
title: "fix(macrodb): enable hot_standby_feedback for the read replica"
date: 2026-10-14
area: "macrodb"
crates: []
paths:
  - "infra/stacks/macrodb/index.ts"
severity: internal
source: backfilled
---

# fix(macrodb): enable hot_standby_feedback for the read replica

[#7961](https://github.com/macro-inc/macro/pull/7961), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Since Oct 11 the prod read replica has lagged 5–28 s during US hours: its 12-hour average went from 0.1–1 s to 5.7 s today. Datadog shows why. `postgresql.conflicts.snapshot` on `macro-db-prod-read-replica` went from single digits per 4 h to 2,449, with no lock or buffer-pin conflicts, and web-app logs show Soup queries cancelled with "conflict with recovery". Without `hot_standby_feedback`, vacuum on the primary removes row versions that running replica queries still need. WAL replay then waits up to `max_standby_streaming_delay` (30 s default) before cancelling the query, so every replica read stays stale for that long. That is half of why DM rows kept showing the previous message long after the unread dot appeared; the other half is in #7962.

`hot_standby_feedback=1` makes the replica report its oldest snapshot, so vacuum on the primary keeps those rows. Replay stops waiting and those queries stop being cancelled. It is a dynamic parameter (no reboot) and does nothing on the primary itself, which shares this group.

Tradeoff: a long replica query now holds back vacuum on the primary for as long as it runs (bloat), where before it was cancelled after 30 s. `idle_in_transaction_session_timeout` (5 min) still bounds idle transactions. The v16 group gets the same setting so the planned upgrade keeps it.

The `macrodb` stack has no CI preview or deploy (it is not in `services-config.json`). After merge, apply it with `pulumi up` on `macrodb` dev, then prod.

Left out: which Soup queries started running long enough to conflict on Oct 11.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

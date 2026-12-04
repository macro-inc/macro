---
pr: 8858
title: "fix(calendar): make calendar caches refetch events a writable calendar organizes"
date: 2026-10-26
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg/test/organizer_calendar.rs"
  - "crates/macro_db_client/migrations/20261026184741_log_events_organized_by_a_writable_calendar.sql"
severity: user-facing
source: backfilled
---

# fix(calendar): make calendar caches refetch events a writable calendar organizes

[#8858](https://github.com/macro-inc/macro/pull/8858), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A data migration logs one `UpsertEvent` change per affected event on its inbox's link, so every cache refetches that event on its next sync. An event is affected when it isn't cancelled and its organizer is a writable calendar of an enabled account on the same inbox, other than the inbox's own address. That is the rule `owned_inboxes`' `writable_calendar_ids` feeds since #8830. Dev has 947 such events across 5 inboxes.

It follows `20261024085050_delete_orphaned_calendar_event_grants.sql`: a `-- no-transaction` file with a single `DO` block. One read collects the events. Each batch of 1000 then commits on its own: it bumps each link's counter once and appends that link's rows. It takes the counter locks in link order, as `ChangeLogBatch::commit` does, so it can't deadlock with calendar writes, and no lock outlives a batch.

## How it was found

_not recorded_

## Prevention

A pg test seeds four events: one organized by a writable secondary calendar, one by the inbox's address, one by a read-only shared calendar, and one by someone else. It runs the migration's SQL and checks that only the first is logged, with the counter advanced to match.

## Prior art

_not recorded_

---
pr: 11560
title: "fix(calendar): build calendar_events without the outlook feature"
date: 2026-11-20
area: "calendar"
crates:
  - "calendar_events"
paths:
  - "crates/calendar_events/src/outbound/pg.rs"
severity: user-facing
source: enriched
---

# fix(calendar): build calendar_events without the outlook feature

[#11560](https://github.com/macro-inc/macro/pull/11560), merged 2026-11-20.

## Symptom

Cloud Storage CI failed to compile the calendar crate with Postgres enabled and Outlook disabled.

## Root cause

Two new `UpsertedCalendar` fields in `calendar_events/src/outbound/pg.rs` were consumed only by Outlook. In the other configuration dead code was denied.

## Fix

Both fields and their initializers are conditional on the Outlook feature. The Postgres-only build no longer includes unused fields.

## How it was found

CI reported dead code under `-D warnings`.

## Prevention

No new regression test added.

## Prior art

- [#11523](https://github.com/macro-inc/macro/pull/11523): Added the Outlook-only fields.

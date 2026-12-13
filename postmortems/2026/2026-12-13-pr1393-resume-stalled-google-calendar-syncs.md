---
pr: 1393
title: "fix(calendar): resume stalled Google calendar syncs"
date: 2026-12-13
area: "calendar"
crates:
  - "calendar_events_core"
  - "calendar_events_outbound"
  - "calendar_service"
paths:
  - ".sqlx/query-10bfc9d20c1cc2839d4c28d065090b4f450bc9a73e23ad746473430e52224003.json"
  - ".sqlx/query-29f5d4bb559c022487fe75fb2ab223419db45519a5789ae85d70928b407496fa.json"
  - ".sqlx/query-364997ce86aa91c2c2ae5d96c4e7257def84a4ee6d52b99c32ea350856f9f3b0.json"
  - ".sqlx/query-443ef212730d9aee271334e8d27f834620f24cb44a00cf9496811ee299d92dc2.json"
  - ".sqlx/query-556b0dd3411ed4f9a1daff94c068c75ffb342c2a627ee46a27d983b50fa50c68.json"
  - ".sqlx/query-70d3b40b782de3a49ffaadc6a48acf2a933e2f846fc52036daf64b3bac7a58b3.json"
  - ".sqlx/query-b23222ffc69a568fc9ef3d468dcaab204425a7d4663f9db4ead297ab07642b3f.json"
  - ".sqlx/query-b8a861a01934ef6c17e991fa49ed9e852a355299c8e217363b1198c92a995328.json"
  - ".sqlx/query-c85904d992bea1f2620b61e237f8fc077d3eb406ade7d84e871e0846959c4520.json"
  - ".sqlx/query-d7fc04319a1c1cb94432327a73513c4aa2399b4ae25e4f214e7769a717d0b05d.json"
  - ".sqlx/query-e10fba756a67ef10a1246426a39b99d2aabeb58798f2f56d0fab7c9ec6e330c3.json"
  - ".sqlx/query-f9fcb2f70fec026c6478e927e1b64461c098bb7d9b80a991f106bc53646d1789.json"
  - "apps/docs/product/calendar.mdx"
  - "crates/calendar/calendar_events/AGENTS.md"
  - "crates/calendar/calendar_events/core/src/models.rs"
  - "crates/calendar/calendar_events/core/src/ports.rs"
  - "crates/calendar/calendar_events/core/src/service.rs"
  - "crates/calendar/calendar_events/core/src/service/test.rs"
  - "crates/calendar/calendar_events/outbound/src/google.rs"
  - "crates/calendar/calendar_events/outbound/src/google/test.rs"
  - "crates/calendar/calendar_events/outbound/src/google/test/points.rs"
  - "crates/calendar/calendar_events/outbound/src/pg.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/changes.rs"
  - "crates/macro_db/macro_db_client/migrations/20261213180435_calendar_request_limit_retries.sql"
  - "docs/agent-guide/calendar.md"
  - "services/calendar_service/AGENTS.md"
  - "services/calendar_service/src/calendar_backfill.rs"
  - "services/calendar_service/src/calendar_backfill_adapters.rs"
severity: user-facing
source: written
---

# fix(calendar): resume stalled Google calendar syncs

[#1393](https://github.com/macro-inc/macro-internal/pull/1393).

## Symptom

Google calendars stopped updating indefinitely without a sync warning or a reconnect prompt.

## Root cause

The scheduler required a complete job and the reaper required a prior claim.
An expired, unclaimed publication met neither condition. The worker also
overlooked a reconnect flag already set on the inbox.

Within one calendar, refreshing each changed recurring master needs separate
exception and instance reads. If those calls consumed the inbox budget, the
next delivery replayed the entire delta. Deferrals never failed the job, so
dead lettering and recovery could repeat forever.

## Fix

Republish unclaimed jobs after one hour and check the inbox flag
under the consent lock. Persist completed events and resume unfinished series
before committing the token and deletions. After ten deferrals without
progress, show a sync error and resume after an hour. Further stalls in the
same round wait a day between retries.

## How it was found

A sync freshness check led to an inspection of job, outbox and grant state.
A bounded request gate reproduced the repeated delta in a provider fixture.

## Prevention

Database tests race claims with recovery, protect fresh publications and
exercise reconnect, cooldown and badge clearing. A 260-series regression
requires one feed read and a single final token advance, even when more
than ten deliveries make progress.

## Prior art

- [#6163](2026-09-03-pr6163-dedupe-occurrences-and-reap-wedged-google.md) recovered jobs after a claim.
- [#11496](2026-11-19-pr11496-defer-a-google-sync-round-at-the-inbox-s-request.md) resumed a deferred round between calendars.
- [#12481](2026-11-30-pr12481-stop-routine-syncs-from-starving-new-google.md) preserved publication priority when rearming jobs.

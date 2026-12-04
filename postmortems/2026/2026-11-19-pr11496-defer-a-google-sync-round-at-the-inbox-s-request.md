---
pr: 11496
title: "fix(calendar): defer a Google sync round at the inbox's request limit"
date: 2026-11-19
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
paths:
  - ".sqlx/query-1f32f3e8dcd4dd51b6a7527ba5aec6b73ab4b024c16c78cfc5662f85501b9d7f.json"
  - ".sqlx/query-29f5d4bb559c022487fe75fb2ab223419db45519a5789ae85d70928b407496fa.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/changes.rs"
  - "services/calendar_service/AGENTS.md"
  - "services/calendar_service/src/calendar_backfill.rs"
  - "services/calendar_service/src/calendar_backfill_adapters.rs"
  - "services/calendar_service/src/calendar_ratelimit.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): defer a Google sync round at the inbox's request limit

[#11496](https://github.com/macro-inc/macro/pull/11496), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

"Google Calendar API rate limit reached for this inbox" is not a Google response. It comes from Macro's own per-inbox gate in calendar-service (a Redis sliding window of 300 calls per 60 s), which refuses a call before it is sent. The Google sync treated that refusal like any one-calendar failure: it isolated the calendar and moved on to the next one, which the gate refused too.

An inbox with more calendars than one window admits now hits this every round. Once its calendars are imported, a round makes one call per calendar and finishes in under a minute. So it spends the window partway through the list, and the gate refuses every calendar after that point. Calendars are always walked in Google's list order, so the same calendars at the end of the list are refused every round and never sync. Each round also badges them as failed and logs one warning per calendar. The scheduler then starts the next round five minutes later.

## Fix

The gate refusal now follows the precedent of Outlook's request admission (`defer_outlook_calendar`): the provider error is `Deferred` with a delay, nothing is counted as failed, and the work resumes after the delay.

- **Gate** (`calendar_backfill_adapters.rs`): a refusal returns `CalendarProviderError::deferred` naming the limiter's window. A refused call is not counted, so after one window every call admitted before the refusal has left it.
- **Round** (`GoogleCalendarBackfillService::backfill`): the first `Deferred` refusal, on the calendar list or on a calendar, ends the walk with `GoogleBackfillOutcome::Deferred`. Calendars synced earlier in the walk keep their commits. The rest are not marked failed and stay due. The calendar list is not reconciled, because a partial walk would retire the calendars it never reached.
- **Resume**: the claim now returns the job's `started_at` as `round_started_at`. A deferral keeps it, and a new round (scheduler, push, reaper) clears it as before. A later delivery of the same round skips every calendar whose `synced_at` is at or after the round's start. An inbox with more calendars than one window admits therefore finishes its round over a few deliveries a window apart, instead of re-polling the head of the list each time.
- **Lifecycle** (`defer_google_backfill`): releases the lease, returns the job to `pending`, keeps `started_at`, and leaves the account's status and error untouched.
- **Queue** (`calendar_backfill.rs`): a deferred delivery stays on the queue with its visibility extended by the delay (`Disposition::Defer`). The delay is clamped to 1 s through 5 min, well inside the reaper's 15-minute stall threshold. If the visibility change fails, the message still redelivers after the queue's 60 s visibility timeout.
- **Observability**: the `backfill` span records `calendars`, `calendars_reached`, `resumed_from` (how many calendars earlier deliveries of the round synced), `outcome` (`complete` or `deferred`), `retry_after_s` and `deferred_until`. Each deferral logs one info line, `deferring a Google Calendar account round at the inbox's request limit`, with the same fields. This replaces the per-calendar warnings.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

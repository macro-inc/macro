---
pr: 1232
title: "fix(granola): give up a webhook event after 24 failed attempts"
date: 2026-12-12
area: "granola"
crates:
  - "granola_sync"
paths:
  - "crates/integrations/granola_sync/core/src/models.rs"
  - "crates/integrations/granola_sync/core/src/ports.rs"
  - "crates/integrations/granola_sync/core/src/service.rs"
  - "crates/integrations/granola_sync/outbound/src/accounts/test/reconcile.rs"
  - "crates/integrations/granola_sync/outbound/src/accounts/test/reconcile/round_one.rs"
  - "crates/integrations/granola_sync/outbound/src/pg_repo.rs"
  - "crates/integrations/granola_sync/outbound/src/pg_repo/test.rs"
  - "postmortems/2026/2026-12-12-pr1232-give-up-a-webhook-event-after-24-failed-attempts.md"
severity: internal
source: written
---

# fix(granola): give up a webhook event after 24 failed attempts

[#1232](https://github.com/macro-inc/macro-internal/pull/1232).

## Symptom

Single Granola meeting-sync events were retried hundreds of times
(`attempts=428` on one `granola.sync_meeting` span), each failure logging
connector errors: about 18k a week.

## Root cause

`claim` counted attempts with no limit and `finish` only rescheduled a failed
event (backoff capped at an hour), never completing it. An event that could
never succeed was retried for as long as the connection stayed enabled.

## Fix

`tick` ends an event's 24th failed attempt (`MAX_EVENT_ATTEMPTS`) as
`EventOutcome::GaveUp`; the repository completes it, leaving the connection's
`last_error` set, so it is never claimed again. Throttled attempts still don't
count.

## How it was found

Production error logs and `granola.sync_meeting` span attributes.

## Prevention

A DB-backed test that a given-up event is never claimed again, and a service
test that the capped attempt gives up while the one before it retries.

## Prior art

The backfill path already capped retries with `BACKFILL_PAGE_ATTEMPTS`; the
webhook event path was written without an equivalent.

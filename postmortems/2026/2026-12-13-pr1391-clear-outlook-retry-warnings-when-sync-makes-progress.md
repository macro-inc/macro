---
pr: 1391
title: "fix(calendar): clear Outlook retry warnings when sync makes progress"
date: 2026-12-13
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
  - "macro_db_client"
  - "docs"
paths:
  - ".sqlx/query-0e8eb7ab45d7837d8993cf678d270bfc6992fcf85a8ba2540f1865fc840aa674.json"
  - ".sqlx/query-3baae6683f910607b668ebc171afef4e6aac9d494ba109087b298b3185f23f0d.json"
  - ".sqlx/query-3c2da447e677b3e4065652de74805bbaa335e37ad36d1755b51d404f3d990b96.json"
  - ".sqlx/query-8d608b83ab17653acd165ffa7f20fe0b2154fa8380d7585acc7ba82ebc375856.json"
  - ".sqlx/query-9c1a8a7f2c9e36f81c4be94b80a2e2ec68d3c9971aecbfd9be288b0fbc982970.json"
  - ".sqlx/query-d32cf01dd58bf6294ddf39b315926d93106606f9f4b29b9c761cdd1cc99b3e06.json"
  - ".sqlx/query-e11c60b9fc178faf4d254685c7998dcb2042abcd90d6490b86da9668137e90d6.json"
  - ".sqlx/query-ec78dc422ebcdf891b7c322cf9ad3a996ef5bb39ebe5a22270bb51dde724eaa7.json"
  - "apps/docs/product/calendar.mdx"
  - "crates/calendar/calendar_events/core/src/outlook.rs"
  - "crates/calendar/calendar_events/core/src/ports.rs"
  - "crates/calendar/calendar_events/outbound/AGENTS.md"
  - "crates/calendar/calendar_events/outbound/src/pg.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/outlook.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/sync_health.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/outlook.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/outlook/certification.rs"
  - "crates/email/email_api_client/outbound/README.md"
  - "crates/email/email_api_client/outbound/src/outlook/calendar.rs"
  - "crates/email/email_api_client/outbound/src/outlook/calendar/test.rs"
  - "crates/email/email_api_client/outbound/src/outlook/calendar/test/sync.rs"
  - "crates/email/email_api_client/outbound/src/outlook/transport.rs"
  - "crates/email/email_api_client/outbound/src/outlook/transport/test.rs"
  - "crates/macro_db/macro_db_client/migrations/20261213172356_calendar_sync_provider_error.sql"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): clear Outlook retry warnings when sync makes progress

[#1391](https://github.com/macro-inc/macro-internal/pull/1391).

## Symptom

Outlook calendars showed retry warnings during active imports. A stalled import showed the same message.

## Root cause

Each failed step incremented the calendar counter. Only finishing a round reset it, so unrelated retries accumulated across a long scan. Every retry marked the account in error. The adapter dropped the response status and Graph code.

## Fix

Clear transient errors with each successful checkpoint and refresh viewers when a visible warning clears. Keep retryable failures off the account. Save the status and a bounded machine code separately from the warning.

## How it was found

Calendars with warnings had successful work checkpoints and zero pending attempts. A stalled calendar kept retrying the same listing.

## Prevention

Database tests interleave failures and progress across pages, then exercise a stalled page through deferral and recovery. A simulated provider failure checks stored diagnostics, tracing and viewer refreshes.

## Prior art

- `ac29b78fcf9` and `postmortems/2026/2026-11-18-pr11244-refresh-outlook-viewers-when-a-sync-error-badge.md` cover viewer refreshes on both badge transitions.
- `dd82f4b61cc` and `postmortems/2026/2026-11-05-pr9633-log-outlook-sync-error-changes-for-calendar-caches.md` require a change-log entry when the badge changes.

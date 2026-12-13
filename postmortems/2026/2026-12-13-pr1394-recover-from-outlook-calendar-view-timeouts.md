---
pr: 1394
title: "fix(calendar): recover from Outlook calendar view timeouts"
date: 2026-12-13
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
  - "macro_db_client"
  - "outlook_emulator"
paths:
  - ".sqlx/query-c9a4fb72085dfde210778d6e8377b27348e1904d65ecfc4e178653dd50ba6590.json"
  - ".sqlx/query-fe4d500d4833c890da454fac1efa6011792227e17b8f6103ec090c495fc0c1e5.json"
  - "crates/calendar/calendar_events/core/src/outlook.rs"
  - "crates/calendar/calendar_events/core/src/ports.rs"
  - "crates/calendar/calendar_events/outbound/AGENTS.md"
  - "crates/calendar/calendar_events/outbound/src/pg/outlook.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/outlook.rs"
  - "crates/email/email_api_client/outbound/src/outlook/calendar.rs"
  - "crates/email/email_api_client/outbound/src/outlook/calendar/test.rs"
  - "crates/email/email_api_client/outbound/src/outlook/calendar/test/sync.rs"
  - "crates/email/email_api_client/outbound/src/outlook/transport.rs"
  - "crates/macro_db/macro_db_client/migrations/20261213175348_outlook_calendar_view_page_size.sql"
  - "crates/testing/outlook_emulator/src/test/calendar.rs"
  - "crates/testing/outlook_emulator/src/test/calendar/faults.rs"
  - "crates/testing/outlook_emulator/src/test/calendar/sync.rs"
severity: user-facing
source: written
---

# fix(calendar): recover from Outlook calendar view timeouts

[#1394](https://github.com/macro-inc/macro-internal/pull/1394).

## Symptom

A calendar kept its retry warning for weeks and never completed its first import.

## Root cause

A bounded view requested 1,000 full events at a time. The same continuation repeatedly hit the provider's 30-second timeout. A retry used the identical request even though the worker already fetched the details of every event separately.

## Fix

Request only membership and timing fields. On a listing timeout reduce the page size, keep it for later rounds and restart the current window with a fresh scan ID. A partial scan cannot retire missing events.

## How it was found

The work row had completed three pages. Traces showed a 504 at 30 seconds on the fourth page, well inside the client's deadline.

## Prevention

A database-backed adapter test times out page four, moves the page boundaries on retry and checks event membership through the next round. Additional tests cover the page-size floor, client deadlines and delta checkpoints.

## Prior art

- `cb0d7f7c882` separates a first import's near window from the whole scan. A retry preserves that distinction.
- `9deccf29e68` and `postmortems/2026/2026-12-13-pr1391-clear-outlook-retry-warnings-when-sync-makes-progress.md` tie warnings to consecutive failures and retain provider diagnostics.

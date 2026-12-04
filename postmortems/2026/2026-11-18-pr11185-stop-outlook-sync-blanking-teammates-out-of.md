---
pr: 11185
title: "fix(calendar): stop Outlook sync blanking teammates' out-of-office rows"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
  - "macro_db_client"
paths:
  - ".sqlx/query-dc6645a829c85f9b18cdf7eb47a0c37ed358c11f4604d560eece5c00c9cad8d0.json"
  - ".sqlx/query-ec5e2eb48cc4c47763914c9344cf986755d5a3c590205a0674f405335ff63528.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs"
  - "crates/macro_db_client/migrations/20261118010438_calendar_projection_team_ooo_hint.sql"
  - "docs/design/calendar-team-sharing.md"
severity: user-facing
source: enriched
---

# fix(calendar): stop Outlook sync blanking teammates' out-of-office rows

[#11185](https://github.com/macro-inc/macro/pull/11185), merged 2026-11-18.

## Symptom

Outlook sync could repeatedly blank teammates' out-of-office overlays and show sidebar loading placeholders.

## Root cause

The Outlook projection relay and account discovery always sent the team out-of-office refresh hint, even when an event was unrelated or discovery changed nothing.

## Fix

The projection outbox records the hint when an event becomes or was out of office and preserves it across pending revisions. Outlook discovery refreshes only on calendar changes and scopes the hint to relevant changes.

## How it was found

A dev calendar reimport reproduced rapid switching between overlay data and placeholders.

## Prevention

`crates/calendar_events/src/outbound/pg/test/outlook.rs` and `crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs` cover event and discovery changes.

## Prior art

- [#9349](https://github.com/macro-inc/macro/pull/9349): scoped the equivalent refresh hint for Google sync.

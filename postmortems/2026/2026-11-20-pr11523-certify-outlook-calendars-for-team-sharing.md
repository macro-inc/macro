---
pr: 11523
title: "fix(calendar): certify Outlook calendars for team sharing"
date: 2026-11-20
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
paths:
  - ".sqlx/query-18c97155bcd48cd5e0f087e795879737a916a36d8b65afd54d901dffd47b2522.json"
  - ".sqlx/query-328dabe6209656b04affd2ee2ea2a738c4fa290a30bb16627e3dee2d46ce07fa.json"
  - ".sqlx/query-6c31932d2c58ff657c1bd804d3937187317ad203c49d65809966e7470bef1953.json"
  - ".sqlx/query-7e6c8c6e6d7c3665be5471680ba5aaec1a31b48bb4f3a489b9359f935c9201b5.json"
  - ".sqlx/query-971b3cd73f631d0045df6b12cdc56296f86a402b55d5ee6ffd0b398a144c3d08.json"
  - ".sqlx/query-af8c77041b4653fc273f2a3467c9b5b6bb20e9b0be75577f8bf4043b6c7747e6.json"
  - ".sqlx/query-ea223603d5984e46653cb2742424ce0fa1e00a83262fd61d855a75f6df21e8ff.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/source_access.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook/certification.rs"
  - "crates/calendar_events/src/outbound/pg/test/team_refresh.rs"
  - "crates/calendar_events/src/outbound/pg_team.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/mutations.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs"
  - "docs/design/calendar-team-sharing.md"
severity: user-facing
source: enriched
---

# fix(calendar): certify Outlook calendars for team sharing

[#11523](https://github.com/macro-inc/macro/pull/11523), merged 2026-11-20.

## Symptom

Outlook users could show unavailable team-calendar coverage and their out-of-office events could be absent from teammates' overlays.

## Root cause

Team reads required a certified calendar and sources verified under its current role. Only Google sync certified calendars.

## Fix

Outlook checkpoint completion certifies full scans and retains valid certification on delta rounds. Discovery and checkpoint handling schedule verification after role changes and avoid certifying unreadable content.

## How it was found

_not recorded_

## Prevention

`crates/calendar_events/src/outbound/pg/test/outlook/certification.rs` and `crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs` cover certification and sync changes.

## Prior art

None found.

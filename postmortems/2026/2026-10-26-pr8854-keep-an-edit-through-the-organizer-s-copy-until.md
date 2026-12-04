---
pr: 8854
title: "fix(calendar): keep an edit through the organizer's copy until Google carries it to the invitation"
date: 2026-10-26
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
paths:
  - ".sqlx/query-1f31de67de85f367d32a920725f87d7fd989f758e63107b4aafd9a2bcc97a87c.json"
  - ".sqlx/query-8f9c0f8f96a13eb9359f3d138afff1d55b4ade3672cd91c6cf915fba01351aa8.json"
  - ".sqlx/query-9ec1148c97987fb75e99f5b987f2c91ed108eed79d4941673cf04ee314b7a393.json"
  - ".sqlx/query-b36c119013aeae33ffcc6a71d8900b07604ade59b1f59fc8d5c30b1ef5fd25a3.json"
  - ".sqlx/query-bcf6ec578621b7502055b023c6312a4073c30a4a4e91bc050dc46d2bd47a2c87.json"
  - ".sqlx/query-cf092844dd9549bef761a4e47609b3cd5b166047fd7cab43dcad0cc9b536097e.json"
  - ".sqlx/query-d6628ccd51d8ea650b8236fde30efc7ded53259dc388232b83a12150cdf7b819.json"
  - ".sqlx/query-ef042963b65b41dcbca15877481f372288c733fde78133298dcf5030a49771a5.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/mutations/organizer_copy.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/mutations/test/organizer_copy.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test/organizer_calendar.rs"
  - "crates/macro_db_client/migrations/20261026194846_calendar_events_content_updated_at.sql"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): keep an edit through the organizer's copy until Google carries it to the invitation

[#8854](https://github.com/macro-inc/macro/pull/8854), merged 2026-10-26.

## Symptom

After an organizer edited a meeting from a secondary calendar, the old title, description, or guest list could reappear until the provider updated the primary invitation.

## Root cause

The canonical invitation copy remained behind the organizer write and could overwrite content in both the readback and subsequent sync.

## Fix

`calendar_events/src/outbound/pg.rs` records the organizer write's freshness in `content_updated_at`. Reads and sync preserve that edit until the canonical copy is at least as fresh.

## How it was found

_not recorded_

## Prevention

`crates/calendar_events/src/domain/mutations/test/organizer_copy.rs` and `crates/calendar_events/src/outbound/pg/test/organizer_calendar.rs` cover organizer edits and canonical freshness.

## Prior art

- [#8830](https://github.com/macro-inc/macro/pull/8830): Enabled editing a meeting through its secondary organizer calendar.

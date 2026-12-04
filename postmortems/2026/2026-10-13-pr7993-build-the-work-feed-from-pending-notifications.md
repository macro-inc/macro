---
pr: 7993
title: "fix(soup): build the work feed from pending notifications only"
date: 2026-10-13
area: "soup"
crates:
  - "macro_db_client"
  - "soup"
paths:
  - "crates/macro_db_client/migrations/20261013193738_user_notification_user_pending_idx.down.sql"
  - "crates/macro_db_client/migrations/20261013193738_user_notification_user_pending_idx.up.sql"
  - "crates/soup/fixtures/work_feed.sql"
  - "crates/soup/src/domain/models.rs"
  - "crates/soup/src/outbound/pg_soup_repo/work_feed.rs"
  - "crates/soup/src/outbound/pg_soup_repo/work_feed/query.sql"
  - "crates/soup/src/outbound/pg_soup_repo/work_feed/test.rs"
severity: user-facing
source: enriched
---

# fix(soup): build the work feed from pending notifications only

[#7993](https://github.com/macro-inc/macro/pull/7993), merged 2026-10-13.

## Symptom

The Home work feed often timed out or errored while querying the read replica.

## Root cause

The attention query in `pg_soup_repo/work_feed.rs` grouped a viewer's full notification history before filtering completed entries. The own-work path also searched notifications by entity across users.

## Fix

Read pending notifications once through a partial user index and reuse them for both candidate streams. When own work fills a page, use its oldest placement as a lower bound for pending notifications.

## How it was found

Feed spans and replica logs showed recovery-conflict cancellations. Database telemetry showed disk-read waits.

## Prevention

`soup/src/outbound/pg_soup_repo/work_feed/test.rs` and `soup/fixtures/work_feed.sql` cover a newer done notification coexisting with older pending attention.

## Prior art

- [#7821](https://github.com/macro-inc/macro/pull/7821): Introduced the work-feed candidate query.

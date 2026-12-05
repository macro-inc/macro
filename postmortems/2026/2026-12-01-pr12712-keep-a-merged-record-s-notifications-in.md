---
pr: 12712
title: "fix(crm): keep a merged record's notifications in Notifications"
date: 2026-12-01
area: "crm"
crates:
  - "crm"
  - "macro_db_client"
  - "notification"
paths:
  - ".sqlx/query-5318c4583a604821360f30c900a90e8cec1e961aead8e5f4f23fd1f73a4b69ed.json"
  - ".sqlx/query-5b1aead1f228a5fbca3871837e9b8216086b36e0704f371dd1f734c0a725ba70.json"
  - ".sqlx/query-b8b8ef3d5a1eecf85269187824f99d86155d7c9b176af15e05b65548b97d3831.json"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/outbound/companies_repo/test/record_merge.rs"
  - "crates/crm/src/outbound/record_merge.rs"
  - "crates/macro_db_client/migrations/20261201074055_file_crm_notifications_under_surviving_record.sql"
  - "crates/macro_db_client/migrations/20261201074105_refile_merged_crm_record_notifications.sql"
  - "crates/notification/AGENTS.md"
  - "crates/notification/src/outbound.rs"
  - "crates/notification/src/outbound/merge.rs"
  - "crates/notification/src/outbound/merge/test.rs"
  - "crates/notification/src/outbound/repository.rs"
  - "crates/notification/src/outbound/repository/test.rs"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): keep a merged record's notifications in Notifications

[#12712](https://github.com/macro-inc/macro/pull/12712), merged 2026-12-01.

## Symptom

Notifications for a merged-away company or contact disappeared from the inbox after a merge.

## Root cause

The merge removed the original record but left notifications filed under its ID. The inbox candidate query requires an existing record for that ID.

## Fix

Call `notification::outbound::merge::refile_notifications_in` from `move_owned_rows`. Move both the notification and recipient entity references in the merge transaction and log the changed rows.

## How it was found

_not recorded_

## Prevention

Cover refiling in `crates/notification/src/outbound/merge/test.rs` and record merges in `crates/crm/src/outbound/companies_repo/test/record_merge.rs`.

## Prior art

None found.

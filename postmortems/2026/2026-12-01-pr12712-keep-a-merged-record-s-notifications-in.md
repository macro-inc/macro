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
source: backfilled
---

# fix(crm): keep a merged record's notifications in Notifications

[#12712](https://github.com/macro-inc/macro/pull/12712), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

After a merge, Notifications stopped listing the notifications filed under the merged-away company or contact, such as a mention in its Discussion. The notification API still returned them; the inbox dropped them on the server. Its candidate query admits a company or contact notification only while a `crm_companies` or `crm_contacts` row with that id exists (`crm_company_gate`, `crm_contact_gate` in `soup`'s `attention.rs`), and a merge deletes the merged row, leaving an alias. The client would have dropped them too: an inbox group needs its entity, and the merged id resolves to none.

## Fix

A merge moves every row that names a merged record through its owner, on the merge's transaction, and logs each change. Notifications were the owner it skipped. `notification::outbound::merge::refile_notifications_in` files a merged record's notifications under the record that stays, together with each recipient's copy of the entity on `user_notification`, which entity reads and the inbox's per-item reads use. `move_owned_rows` calls it after favorites and logs each moved row, the notification and each recipient's, in `crm_merge_changes` with the id it named before. A migration does the same for merges already committed, through the aliases, which name the last record each retired id went into.

Notification ingress is queued and can deliver a mention minutes after it was posted, so one can arrive after the merge, or while it commits, still naming the merged record. A `BEFORE INSERT` trigger on `notification` (`crm_notification_surviving_record`, following the calendar join-request guard) files a company or contact notification under the record that stays. It locks the record `FOR KEY SHARE`. That conflicts with the `FOR UPDATE` a merge takes on its records before it moves anything, and with nothing an ordinary record update takes. So whichever commits first, the notification ends up under the record that stays: an insert that waited finds the record gone and its alias, and a merge that waited refiles the insert. `create_notification` now uses the entity the insert returns for the recipients' copies and for realtime and push delivery, rather than the request's.

The inbox, an entity's unread state and mark-seen then find these notifications on the record that stays, and opening one goes there at its message: the merge already moved the Discussion messages.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

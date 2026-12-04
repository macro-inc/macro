---
pr: 3788
title: "fix(email): notify delegated primaries of new emails in shared inboxes"
date: 2026-06-05
area: "email"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-a577fec197448ea02b8378cc0ddca6fc4fcfc26228c3d3f8f055702598616a64.json"
  - "rust/cloud-storage/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs"
  - "rust/cloud-storage/email_service/src/pubsub/inbox_sync/operations/upsert_message/test.rs"
  - "rust/cloud-storage/macro_db_client/src/macro_user_links.rs"
  - "rust/cloud-storage/macro_db_client/src/macro_user_links/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): notify delegated primaries of new emails in shared inboxes

[#3788](https://github.com/macro-inc/macro/pull/3788), merged 2026-06-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

New emails arriving at a delegated (shared) inbox only notified the inbox owner's macro_id, so primaries delegated via `macro_user_links` never received the `new_email` WS event. `send_notifications` now unions the owner with every primary returned by the new `macro_user_links::get_primaries_for_child`. The companion frontend fix (`019e947b-4f71-74e6-85a8-59802c7ab161`) is still needed for the primary's inbox to update without a refresh.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

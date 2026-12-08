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
source: enriched
---

# fix(email): notify delegated primaries of new emails in shared inboxes

[#3788](https://github.com/macro-inc/macro/pull/3788), merged 2026-06-05.

## Symptom

New mail in a delegated inbox did not send a WebSocket notification to its delegates.

## Root cause

`send_notifications` in `upsert_message.rs` addressed the event to the inbox owner's user ID alone.

## Fix

The handler calls `get_primaries_for_child` and adds the returned users to the owner in a deduplicated recipient set. It then sends the event to that set.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/email_service/src/pubsub/inbox_sync/operations/upsert_message/test.rs` checks the owner with and without delegates. `rust/cloud-storage/macro_db_client/src/macro_user_links/test.rs` verifies the query returns all grantees.

## Prior art

None found.

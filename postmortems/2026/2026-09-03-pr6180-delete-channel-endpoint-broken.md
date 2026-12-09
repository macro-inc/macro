---
pr: 6180
title: "fix(channels): delete channel endpoint broken"
date: 2026-09-03
area: "channels"
crates:
  - "channels"
  - "macro_db_client"
paths:
  - "crates/channels/src/outbound/pg_channels_repo/tests.rs"
  - "crates/macro_db_client/migrations/20260903174515_cascade_contacts_backfill_outbox_on_channel_delete.sql"
severity: user-facing
source: enriched
---

# fix(channels): delete channel endpoint broken

[#6180](https://github.com/macro-inc/macro/pull/6180), merged 2026-09-03.

## Symptom

The delete-channel endpoint could fail when the channel had a contacts backfill outbox row.

## Root cause

`contacts_backfill_outbox_comms_channel_id_fkey` blocked parent deletion while an outbox row referenced the channel.

## Fix

The `20260903174515_cascade_contacts_backfill_outbox_on_channel_delete.sql` migration recreates the foreign key with cascading deletion. Removing a channel can now remove its dependent outbox rows in the same operation.

## How it was found

_not recorded_

## Prevention

`delete_channel_cascades_contacts_backfill_outbox_rows` in `channels/src/outbound/pg_channels_repo/tests.rs` covers the dependent-row case.

## Prior art

None found.

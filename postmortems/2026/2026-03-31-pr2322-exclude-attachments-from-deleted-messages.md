---
pr: 2322
title: "fix(channels): exclude attachments from deleted messages"
date: 2026-03-31
area: "channels"
crates: []
paths:
  - "rust/cloud-storage/channels/.sqlx/query-6958dcc3ad28334546d21a169c3724111cd93d5304bf2d9da4dac7a1cc5ad77d.json"
  - "rust/cloud-storage/channels/fixtures/channels_repo.sql"
  - "rust/cloud-storage/channels/src/outbound/pg_channels_repo.rs"
  - "rust/cloud-storage/channels/src/outbound/pg_channels_repo/tests.rs"
severity: user-facing
source: enriched
---

# fix(channels): exclude attachments from deleted messages

[#2322](https://github.com/macro-inc/macro/pull/2322), merged 2026-03-31.

## Symptom

The channel attachments endpoint showed attachments from soft-deleted messages.

## Root cause

The channel-level attachment query in `pg_channels_repo.rs` joined messages without filtering their `deleted_at` column.

## Fix

The query excludes soft-deleted messages. The message-level attachment lookup remains covered separately, so a deleted thread parent can still be represented in message listings.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/channels/src/outbound/pg_channels_repo/tests.rs` adds `channel_attachments_exclude_deleted_messages` and updates the batch lookup test using the deleted-message fixture.

## Prior art

None found.

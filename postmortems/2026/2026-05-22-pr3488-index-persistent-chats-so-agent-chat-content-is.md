---
pr: 3488
title: "fix(search): index persistent chats so agent chat content is searchable"
date: 2026-05-22
area: "search"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-92e2916a16d165600f457c778ac3db9ae11c6625c948798e19ca19da4a30f3c1.json"
  - "rust/cloud-storage/macro_db_client/fixtures/chat_message_info.sql"
  - "rust/cloud-storage/macro_db_client/src/chat/get.rs"
  - "rust/cloud-storage/macro_db_client/src/chat/get/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): index persistent chats so agent chat content is searchable

[#3488](https://github.com/macro-inc/macro/pull/3488), merged 2026-05-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`get_chat_message_info` had `AND c."isPersistent" = false` in its WHERE clause, so search processing skipped every persistent chat — and DCS creates every agent chat with `is_persistent: true`. Result: agent chat content never made it into OpenSearch, so searches like "codebase brighter" returned nothing. Dropping the filter indexes both persistent and ephemeral chats; soft-delete handling is unchanged. Existing persistent chats still need a one-time backfill via the SPS `/internal/backfill/chats` endpoint to become searchable.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

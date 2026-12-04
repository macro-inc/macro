---
pr: 6781
title: "fix(channels): notification participants should not include people from deleted messages"
date: 2026-09-22
area: "channels"
crates:
  - "channels"
  - "comms_db_client"
paths:
  - ".sqlx/query-3480a69060f20430ed75c05cf9e40734b03ec692b637f99fb61b25f9b7c54583.json"
  - ".sqlx/query-865ff79fbb79a924267e0a407a3506c09d8ac22046625a32300225aa7f4c6ec7.json"
  - ".sqlx/query-eaeb36fcd2e9915d830eb2cdcefb6ab84c37acac7de5fdd06fefbec94abfe956.json"
  - ".sqlx/query-ebf8f0a46be65b6e758f0cb85763b9344434f1fa7d07b309412d49d32a66c2cf.json"
  - "crates/channels/fixtures/channels_repo.sql"
  - "crates/channels/src/outbound/pg_channels_repo.rs"
  - "crates/channels/src/outbound/pg_channels_repo/tests.rs"
  - "crates/channels/src/outbound/pg_side_effect_context.rs"
  - "crates/channels/src/outbound/pg_side_effect_context/tests.rs"
  - "crates/comms_db_client/fixtures/threads.sql"
  - "crates/comms_db_client/src/participants/get_participants.rs"
severity: user-facing
source: enriched
---

# fix(channels): notification participants should not include people from deleted messages

[#6781](https://github.com/macro-inc/macro/pull/6781), merged 2026-09-22.

## Symptom

Deleted channel replies could still influence who was counted as a notification participant.

## Root cause

Participant queries included reply authors or mentions without excluding rows with `deleted_at` set.

## Fix

Check for null `deleted_at` in the relevant query branches in `pg_channels_repo.rs`, `pg_side_effect_context.rs`, and `get_participants.rs`. Both deleted authorship and deleted mentions are skipped.

## How it was found

_not recorded_

## Prevention

Add deleted-reply fixtures and participant coverage in `crates/channels/src/outbound/pg_channels_repo/tests.rs` and `pg_side_effect_context/tests.rs`.

## Prior art

None found.

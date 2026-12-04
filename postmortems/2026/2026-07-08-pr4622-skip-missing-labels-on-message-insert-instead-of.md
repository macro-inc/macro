---
pr: 4622
title: "fix(email): skip missing labels on message insert instead of erroring"
date: 2026-07-08
area: "email"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-089ddab77c715460d9e8573812b50ba5b5eb4ba617f613b80c1ac772db727669.json"
  - "rust/cloud-storage/.sqlx/query-345333b49aa634cf527c0d5c10f6064359b93f5cadb52da18c5e12a50cf50ae1.json"
  - "rust/cloud-storage/.sqlx/query-4cc83ea0dfe3d47bf30c18701f37f77a52760d279c5dbdeae68b88d329d8c124.json"
  - "rust/cloud-storage/.sqlx/query-6f84ce5949c02518f69930a6a30b78c285f0440e2c5157d1ef2ee614cc2105f3.json"
  - "rust/cloud-storage/.sqlx/query-85423841a8e715417d2e6c4c210b096a1aedea8c4bb63029e0024bce1e5029f9.json"
  - "rust/cloud-storage/.sqlx/query-9460f97a5fe2c0ddb08e81f8ded812694d0f7408053c49c3e58ecca561d67c64.json"
  - "rust/cloud-storage/.sqlx/query-ae83e71bca66496aa73ef46a875f60a2fed05e3d27e6e1b12c35f6cebae2c534.json"
  - "rust/cloud-storage/.sqlx/query-cebafd0d72b44d2f63bce484750fcab2a26f543e5a6ca992e38bdb662dc7c2f4.json"
  - "rust/cloud-storage/email_db_client/src/labels/insert.rs"
severity: user-facing
source: backfilled
---

# fix(email): skip missing labels on message insert instead of erroring

[#4622](https://github.com/macro-inc/macro/pull/4622), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`insert_message_labels` bails with "Could not find all expected labels in database after upsert" when any of a message's `provider_label_ids` has no row in `email_labels`, failing the entire message-insert transaction.

The invariant it enforces has a real race window: `email_labels` is only populated by `sync_labels` (full Gmail `labels.list` diff), which runs at inbox-sync notification time and backfill init — but the per-message SQS work is processed later and `messages.get` returns the message's *current* labels. A label created and applied between the sync snapshot and the async `UpsertMessage` processing arrives on the message before its label row exists, and the whole insert fails.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

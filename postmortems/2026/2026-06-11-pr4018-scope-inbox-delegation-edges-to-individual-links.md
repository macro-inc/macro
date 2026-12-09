---
pr: 4018
title: "fix(email): scope inbox delegation edges to individual links"
date: 2026-06-11
area: "email"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-11ac63a8975bc8587b4c3b8f64201b8999a0cec4a928d253fb4fa49f78a8626e.json"
  - "rust/cloud-storage/.sqlx/query-2d75503f9dbc9a548bfd0737f7cf557b5bc3ca68a2cabd601fc6c91542ca3938.json"
  - "rust/cloud-storage/.sqlx/query-355bb8b76dffeb7dbf8fef2270f49e6502607b652baf2bdca866d5f0ced08774.json"
  - "rust/cloud-storage/.sqlx/query-4d2bcb836116798691afde6c2acb7aa4f7feff671978130668fbd8fc49493246.json"
  - "rust/cloud-storage/.sqlx/query-5c96439218818e8e913f53a8561b809af6a05dc56767f5df313f56c0adb0d07d.json"
  - "rust/cloud-storage/.sqlx/query-784ccf892cef52cc1a3d1d0c5b392c49cb431c1f4c3eef8648f2af230f2d39bc.json"
  - "rust/cloud-storage/.sqlx/query-9a360686b555a05569f9f679e0e774f6d1d2d0bb27eb3d7599037b0139870a53.json"
  - "rust/cloud-storage/.sqlx/query-a159bcbeb3f71ebe7c42e184727f0f241ea8f7382e4793534daaf066567fc209.json"
  - "rust/cloud-storage/.sqlx/query-b453c431475246f0c3e5951aa301bade0f476dd6139e43d0f2420ae9fdca3028.json"
  - "rust/cloud-storage/.sqlx/query-d1eba683c01a615159db5a2aba7090ecb587e9c53c9875c1bc84b582be547ca1.json"
  - "rust/cloud-storage/.sqlx/query-d82e7e5bf7e54af1ffd3e03e084b05c4325e55a256367560513987dcf85d901b.json"
  - "rust/cloud-storage/.sqlx/query-e82b920450ded09debcd219dbe7a34dbde810b6b60c8d8a0854ee49ac57a7c02.json"
  - "rust/cloud-storage/.sqlx/query-f5f17b4541173ce2963dbcce46cfc30fe9a30c6301dc466f8a31b4932f6c1c5c.json"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/link.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/test/link.rs"
  - "rust/cloud-storage/email_db_client/src/links/get.rs"
  - "rust/cloud-storage/email_db_client/src/links/get/test.rs"
  - "rust/cloud-storage/email_service/src/api/email/init.rs"
  - "rust/cloud-storage/email_service/src/api/email/links/access.rs"
  - "rust/cloud-storage/email_service/src/api/email/links/delete.rs"
  - "rust/cloud-storage/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs"
  - "rust/cloud-storage/email_service/src/pubsub/link_manager/process.rs"
  - "rust/cloud-storage/entity_access/src/outbound/pg_access_repo/queries/mod.rs"
  - "rust/cloud-storage/entity_access/src/outbound/pg_access_repo/queries/test.rs"
  - "rust/cloud-storage/entity_access/src/outbound/pg_access_repo/queries/thread_access.rs"
  - "rust/cloud-storage/entity_access/src/outbound/pg_access_repo/queries/thread_access/test.rs"
  - "rust/cloud-storage/macro_db_client/migrations/20260611183443_macro_user_links_link_granular.sql"
  - "rust/cloud-storage/macro_db_client/src/macro_user_links.rs"
  - "rust/cloud-storage/macro_db_client/src/macro_user_links/test.rs"
  - "rust/cloud-storage/macro_db_client/src/shared_inbox.rs"
  - "rust/cloud-storage/macro_db_client/src/shared_inbox/test.rs"
severity: user-facing
source: enriched
---

# fix(email): scope inbox delegation edges to individual links

[#4018](https://github.com/macro-inc/macro/pull/4018), merged 2026-06-11.

## Symptom

After sharing one inbox, connecting another mailbox could make the new mailbox visible to the existing delegates.

## Root cause

`macro_user_links` scoped delegation to a child account, and email link queries matched grants by the account ID.

## Fix

The migration requires a specific email `link_id` on every grant and cascades grant deletion on link removal. Email link reads join on that ID so access is limited to the granted mailbox.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/email/src/outbound/email_pg_repo/test/link.rs` checks that a second inbox is excluded. `scoped_delegation_sees_only_its_link` in `rust/cloud-storage/email_db_client/src/links/get/test.rs` covers the scoped lookup.

## Prior art

- [#3771](https://github.com/macro-inc/macro/pull/3771): required an email link to exist before creating the delegation edge.

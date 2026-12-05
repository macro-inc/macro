---
pr: 1489
title: "fix(email): Attachment sharing"
date: 2026-02-12
area: "email"
crates: []
paths:
  - "js/app/packages/core/component/AI/signal/attachment.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
  - "rust/cloud-storage/document_storage_service/justfile"
  - "rust/cloud-storage/email_db_client/.sqlx/query-3c570d90cccdcc4d4546ecd377500c4882b1c7fb6c56e822cc4dfb8d4191dce4.json"
  - "rust/cloud-storage/email_db_client/.sqlx/query-b3bb26f4b163d8bea13a5a3fb0ea3d89543ceaefae74f8962e4504196d0b76c2.json"
  - "rust/cloud-storage/email_db_client/.sqlx/query-be835e7de49553e947e0d265f8f681321d099febed2ed002dac6d706bf4ec173.json"
  - "rust/cloud-storage/email_db_client/src/attachments/provider/mod.rs"
  - "rust/cloud-storage/email_db_client/src/attachments/provider/upload.rs"
  - "rust/cloud-storage/email_service/src/api/email/attachments/get_document_id.rs"
  - "rust/cloud-storage/email_service/src/bin/backfill_gmail_attachments/upload.rs"
  - "rust/cloud-storage/email_service/src/pubsub/backfill/backfill_attachment.rs"
  - "rust/cloud-storage/email_service/src/util/redis/lock.rs"
  - "rust/cloud-storage/email_service/src/util/redis/mod.rs"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-1435acbba365796ddcb6ddbef86f4ebf664cffc44082996f6b60a60373c28f75.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-4eece2777920eb0f5c4d2746221fb5b8070dbb37abe0dda364ed27e46eae230e.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-63492b018803ce26db5891964a0f52f37d2f54bd8243265c6561f4423af8617c.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-9cd40fbb1ade51e9e0d49792839d1a363cada017252a6f653c2272608189bcc4.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-f2d5d7aea9918978cd69c14f8afe24156c2fa387e001ee8eaf57e4a70a106069.json"
  - "rust/cloud-storage/macro_db_client/fixtures/document_access_via_email_thread.sql"
  - "rust/cloud-storage/macro_db_client/src/document/mod.rs"
  - "rust/cloud-storage/macro_db_client/src/share_permission/access_level/chat.rs"
  - "rust/cloud-storage/macro_db_client/src/share_permission/access_level/chat_tests.rs"
  - "rust/cloud-storage/macro_db_client/src/share_permission/access_level/document.rs"
  - "rust/cloud-storage/macro_db_client/src/share_permission/access_level/document_tests.rs"
  - "rust/cloud-storage/macro_db_client/src/share_permission/access_level/project.rs"
  - "rust/cloud-storage/macro_db_client/src/share_permission/access_level/project_tests.rs"
  - "rust/cloud-storage/macro_db_client/src/share_permission/access_level/thread.rs"
  - "rust/cloud-storage/macro_db_client/src/share_permission/access_level/thread_tests.rs"
severity: user-facing
source: enriched
---

# fix(email): Attachment sharing

[#1489](https://github.com/macro-inc/macro/pull/1489), merged 2026-02-12.

## Symptom

A user with access to a shared email thread could not view or download its attachments.

## Root cause

Attachment access depended on ownership of the email link, and the document permission lookup did not inherit access from the parent thread.

## Fix

`get_highest_access_level_for_document` accounts for permissions inherited from an attachment's email thread. The email service's `get_document_id` handler can return existing documents for shared users and coordinates uploads through a lock and a second existence check.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

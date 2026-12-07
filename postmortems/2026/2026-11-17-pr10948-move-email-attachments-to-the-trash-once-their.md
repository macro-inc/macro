---
pr: 10948
title: "fix(drive): move email attachments to the Trash once their mail is gone"
date: 2026-11-17
area: "drive"
crates:
  - "document_storage_service"
  - "documents"
  - "email"
  - "macro_db_client"
  - "sdk"
  - "search_processing_service"
  - "soup_realtime"
  - "web"
  - "webhook"
paths:
  - ".sqlx/query-189754bbb5303a1d45fffdad61ea056a78210cba1fabffaae263604ccaff230b.json"
  - ".sqlx/query-193ef2319fdb7a066e1fb5254a7454564228553885d5692bee8837b79e873aee.json"
  - ".sqlx/query-3975e4f79cd86c9f7cc797d901b7fe1d6ecdd6ed5d638b495045dbe415b68999.json"
  - ".sqlx/query-42dc8f0a1b20559f8c888c8ce94697e302ffdcb5464850c43326b73a69509f97.json"
  - ".sqlx/query-4467ecc8fbbdb8eb73cadeeca6bdf26750b69d36c9b283b395fe200cfacbf392.json"
  - ".sqlx/query-54b5f15acf52b61accaf6b66563869557ab0aef02bcefa3567e9c859a0c983ad.json"
  - ".sqlx/query-63e696d7fc5e2a13ca93243d150bf90bbdda62e597ed4def3ae9b34575f0d267.json"
  - ".sqlx/query-93f7ecb90fa4e297b3cca388efa1d9f184ac02ad5f2add5acdae1a7dfc8e2a07.json"
  - ".sqlx/query-b443f4b5fc791190e73f1136e9c2da12017b6050ff9ee67675af70682b511a27.json"
  - ".sqlx/query-de4863c949314afb840b87054e86d438dacb4570f1239080bf44f8d6a7e2fc79.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailAttachmentsReleasedMetadata.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/documents/AGENTS.md"
  - "crates/documents/examples/documents_consumer.rs"
  - "crates/documents/src/domain.rs"
  - "crates/documents/src/domain/activity.rs"
  - "crates/documents/src/domain/events.rs"
  - "crates/documents/src/domain/released_attachments.rs"
  - "crates/documents/src/domain/released_attachments/test.rs"
  - "crates/documents/src/outbound.rs"
  - "crates/documents/src/outbound/pg_document_repo.rs"
  - "crates/documents/src/outbound/pg_document_repo/create.rs"
  - "crates/documents/src/outbound/pg_document_repo/tests.rs"
  - "crates/documents/src/outbound/pg_document_repo/tests/email_link_trashed.rs"
  - "crates/documents/src/outbound/pg_released_attachments.rs"
  - "crates/documents/src/outbound/pg_released_attachments/test.rs"
  - "crates/email/AGENTS.md"
  - "crates/email/src/outbound/mailbox_pg/purge/test.rs"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/migrations/20261116200143_trash_released_email_attachment_documents.sql"
  - "crates/macro_db_client/tests/released_email_attachment_documents.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test.rs"
  - "crates/webhook/src/domain/ingestion.rs"
  - "crates/webhook/src/domain/ingestion/test.rs"
  - "docs/agent-guide/files.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/events/hydrate/document.ts"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/lib.rs"
  - "services/document_storage_service/src/released_attachments.rs"
  - "services/document_storage_service/src/server.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/document.rs"
severity: user-facing
source: enriched
---

# fix(drive): move email attachments to the Trash once their mail is gone

[#10948](https://github.com/macro-inc/macro/pull/10948), merged 2026-11-17.

## Symptom

Files opened from email attachments could appear as ordinary My Files entries after the original message or mailbox was removed.

## Root cause

Cascading deletion removed the `document_email` link without removing or trashing the attachment document. Drive used that link to distinguish attachments from owned files.

## Fix

A database trigger queues documents whose links were removed. The document storage worker drains the queue, verifies that a file was not relinked or adopted, and trashes eligible documents through the normal document writes.

## How it was found

_not recorded_

## Prevention

`crates/macro_db_client/tests/released_email_attachment_documents.rs` covers the queue trigger. `crates/documents/src/domain/released_attachments/test.rs` and `crates/documents/src/outbound/pg_released_attachments/test.rs` cover processing and trash decisions.

## Prior art

None found.

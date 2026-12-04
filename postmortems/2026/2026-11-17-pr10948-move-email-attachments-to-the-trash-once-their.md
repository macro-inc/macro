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
source: backfilled
---

# fix(drive): move email attachments to the Trash once their mail is gone

[#10948](https://github.com/macro-inc/macro/pull/10948), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

An email attachment opened from mail becomes a Drive document. Drive tells it apart from the owner's own files only by its `document_email` link: My Files lists documents without one. That link is deleted by cascade whenever the mail goes: a mailbox purge (disconnect, reconnect, account deletion, the automatic removal of inactive mailboxes), a message deleted at the provider, a draft sent or discarded, or a replaced attachment. The document has no foreign key to the mail, so it survives as a plain file and shows up in My Files. A removed mailbox can leave thousands of them for one user. Re-importing the mail never reclaims them, because reuse by content hash only matches documents that still carry a link.

## Fix

```
DELETE ... (any path; cascades included)
  └─ document_email AFTER DELETE, FOR EACH STATEMENT (transition table)
       └─ INSERT every existing document it unlinked INTO released_email_attachment_documents
          ON CONFLICT DO UPDATE released_at; pg_notify('email_attachment_documents_released')

document_storage_service: released_attachments::run (LISTEN + 1 min sweep)
  └─ ReleasedAttachmentService::drain, at most 20 batches per round
       └─ per batch, one transaction:
            claim up to 500 rows (FOR UPDATE SKIP LOCKED, deleted from the queue)
            lock the documents in id order (FOR UPDATE)
            classify each: relinked / trash / keep (adopted, or already in the Trash)
            trash: Pin + UserHistory rows, "deletedAt", entity registry mark
          after commit: one document.email_attachments_released event per batch
          (trashed and kept ids)
```

The trigger only records ids, so a purge statement pays for one indexed insert per released document and nothing else. The trash itself happens in the documents domain, through the same writes as a document's own trash, and announces itself on Kafka like the documents of a trashed folder do.

Each claimed id is checked again at trash time, and its queue row is deleted whatever the outcome:

- it still has a `document_email` link, or has one again: skipped (relinked);
- it is gone: skipped (missing);
- it is already in the Trash: kept as it is;
- its owner adopted it (it is in a folder; someone other than the owner has a grant on it; its sharing was changed after import; it has a second version; it has a PDF highlight or placed comment; or it has a comment thread): kept as it is;
- otherwise it goes to the Trash.

Trashed and kept documents alike are no longer email attachments, and the event names both, so search (a follow-up indexes the attachment status) can update every one of them. Queueing documents already in the Trash means a later restore brings back a plain file.

The trigger queues documents that still look linked too: two transactions removing a document's last two links each still see the other's link, so only the worker can tell once both commit. A document already queued is updated rather than skipped; the update's row lock keeps the worker's `SKIP LOCKED` claim off it until the deleting transaction commits, so the worker never decides while a link is still being removed.

`document_email.document_id` references `Document`, so writing a link takes a key-share lock on the document's row. Once the batch holds `FOR UPDATE` on the row, nothing can relink the document before the batch commits. Reuse by content hash reads its candidate outside that lock, so the link now goes through `create::link_live_document_email`, which takes the key-share lock and checks `deletedAt` in the link's own transaction: a document the drain trashed after the lookup is never linked, and the import creates a new one instead.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/documents/src/outbound/pg_document_repo/tests.rs`
- `crates/documents/src/outbound/pg_document_repo/tests/email_link_trashed.rs`
- `crates/macro_db_client/tests/released_email_attachment_documents.rs`

## Prior art

_not recorded_

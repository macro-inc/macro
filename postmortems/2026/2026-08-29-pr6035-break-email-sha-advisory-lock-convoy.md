---
pr: 6035
title: "fix(documents): break email-sha advisory lock convoy"
date: 2026-08-29
area: "documents"
crates:
  - "documents"
  - "macro_db_client"
paths:
  - ".sqlx/query-1a543ca6772d6aeb55973a1569dde96d386117e25e82f2b2497249eaa08e0515.json"
  - ".sqlx/query-5a9a8adfb252636418fcf651c15161fc20de39e58275ad8df06acee434b26cde.json"
  - ".sqlx/query-8272b8f2a5392c9b47c7f806a68a95ea66a862a2c61e79f118400683c1882e2f.json"
  - "crates/documents/src/domain/ports.rs"
  - "crates/documents/src/outbound/pg_document_repo.rs"
  - "crates/documents/src/outbound/pg_document_repo/create.rs"
  - "crates/documents/src/outbound/pg_document_repo/tests.rs"
  - "crates/macro_db_client/migrations/20260829020240_document_instance_sha_index.sql"
  - "crates/macro_db_client/migrations/20260829020258_document_instance_document_id_created_at_index.sql"
severity: user-facing
source: backfilled
---

# fix(documents): break email-sha advisory lock convoy

[#6035](https://github.com/macro-inc/macro/pull/6035), merged 2026-08-29.

## Symptom

`macro-db-prod` hit a CPU / `Lock:transactionid` convoy on email attachment import.

`POST /documents` with `email_attachment_id` takes `pg_advisory_xact_lock(hashtext(owner), hashtext(sha))`, then looks for a reusable live email document. The lookup walked every live document for the owner and, on a miss, kept that lock through insert. Concurrent imports waited on the holder’s xid. Sample traces showed ~11s before insert; last 2h p95 was ~13.6s.

## Root cause

_not recorded_

## Fix

Outbound `PgDocumentRepo` only (hexagonal: domain still just calls `import_email_attachment_document`).

1. **Invert the lookup** into two queries so Postgres cannot plan “all live docs for this owner”:
   - Sha probe: `DocumentInstance` by sha, owner applied as a **scalar PK lookup** on `Document`. A `JOIN` / `EXISTS` is rewritten to drive from the owner index (verified locally). Reuse is per-owner, so a popular sha (logo, signature) must not `fetch_all` every tenant’s hits.
   - Then PK-filter those ids for owner, not deleted, `document_email`, latest-instance sha.
2. **Indexes** (`CONCURRENTLY`, `-- no-transaction`, one statement each):
   - `idx_document_instance_sha` on `"DocumentInstance"(sha)`
   - `idx_document_instance_document_id_created_at` on `("documentId", "createdAt" DESC)` for the latest-instance subquery
3. **Shrink the lock**: unlocked reuse when the attachment is already linked or a live email doc with that sha already exists. The advisory lock is only taken when a concurrent import might insert the first document for `(owner, sha)`.

`create_document` is unchanged and still allows the same sha as an email document. No unique `(owner, sha)` constraint.

## How it was found

_not recorded_

## Prevention

`cargo test -p documents -- test_import_email_attachment test_create_document_does_not_reuse_email`



<div><a href="https://cursor.com/agents/bc-31a3b85c-aa38-447b-bd3b-cb11174006fb?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-31a3b85c-aa38-447b-bd3b-cb11174006fb&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

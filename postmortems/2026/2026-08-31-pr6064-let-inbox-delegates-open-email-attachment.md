---
pr: 6064
title: "fix(email): let inbox delegates open email attachment documents"
date: 2026-08-31
area: "email"
crates:
  - "entity_access"
  - "macro_db_client"
paths:
  - ".sqlx/query-42f11323f1ef8158152eac2e80b8c5f2565184548e269274b19ad675c8e414f5.json"
  - ".sqlx/query-9a7907bed661dcc50e55fc6763766da981e1bc7a1530a8a44c869d11e3f52124.json"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/document_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/document_access/test.rs"
  - "crates/macro_db_client/fixtures/document_access_via_email_thread.sql"
severity: user-facing
source: enriched
---

# fix(email): let inbox delegates open email attachment documents

[#6064](https://github.com/macro-inc/macro/pull/6064), merged 2026-08-31.

## Symptom

A user delegated access to an inbox could open threads but could not open their attachments.

## Root cause

`get_document_access` never derived permission from the attachment's `document_email` relationship.

## Fix

Add an email-thread arm to `document_access.rs`. Inbox owners and delegates inherit Edit, while a thread-level grant inherits View to account for attachments deduplicated across threads.

## How it was found

_not recorded_

## Prevention

Update `crates/entity_access/src/outbound/pg_access_repo/queries/document_access/test.rs` and `crates/macro_db_client/fixtures/document_access_via_email_thread.sql` for attachment permission inheritance.

## Prior art

- [#1489](https://github.com/macro-inc/macro/pull/1489): It introduced thread-to-document permission inheritance.
- [#2418](https://github.com/macro-inc/macro/pull/2418): Its rewrite dropped the earlier inheritance path.

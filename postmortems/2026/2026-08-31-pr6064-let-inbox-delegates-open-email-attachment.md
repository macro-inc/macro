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
source: backfilled
---

# fix(email): let inbox delegates open email attachment documents

[#6064](https://github.com/macro-inc/macro/pull/6064), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Delegates could open a shared inbox's threads but not their attachments: attachment documents are owned by the inbox owner and `get_document_access` never consulted the email relationship (thread→doc inheritance from #1489 was dropped in the #2418 rewrite). Adds a derived arm to the document access query for documents linked via `document_email` — Edit when the caller owns or is delegated (`macro_user_links`) the linked thread's inbox, mirroring the calendar-event delegation predicate, and View from a thread-level grant (a SHA-deduped document can back attachments in other threads, so a per-thread share must not confer write access) — so nothing is materialized and revocation stays automatic.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

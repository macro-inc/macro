---
pr: 670
title: "fix(dss): authorize document and thread routes before checking existence"
date: 2026-12-10
area: "dss"
crates:
  - "document_storage_service"
  - "documents_inbound"
  - "entity_access_inbound"
  - "macro_middleware"
paths:
  - "crates/documents/documents/inbound/src/axum_router/comment_on_text.rs"
  - "crates/documents/documents/inbound/src/axum_router/copy_document.rs"
  - "crates/documents/documents/inbound/src/axum_router/put_snapshot.rs"
  - "crates/documents/documents/inbound/src/axum_router.rs"
  - "crates/documents/documents/inbound/src/axum_router/tests.rs"
  - "crates/entities/access/entity_access/inbound/src/axum_extractors/document.rs"
  - "crates/entities/access/entity_access/inbound/src/axum_extractors/document/test.rs"
  - "crates/entities/access/entity_access/inbound/src/axum_extractors.rs"
  - "crates/platform/http/macro_middleware/AGENTS.md"
  - "crates/platform/http/macro_middleware/src/cloud_storage/document/ensure_document_exists.rs"
  - "crates/platform/http/macro_middleware/src/cloud_storage/thread/ensure_thread_exists.rs"
  - "crates/platform/http/macro_middleware/src/cloud_storage/thread/ensure_thread_exists/test.rs"
  - "postmortems/2026/2026-12-10-pr0-authorize-document-and-thread-routes-before-existence.md"
  - "services/document_storage_service/src/api/annotations.rs"
  - "services/document_storage_service/src/api/documents/permissions_token.rs"
  - "services/document_storage_service/src/api/documents.rs"
  - "services/document_storage_service/src/api/middleware/ensure_document_exists.rs"
  - "services/document_storage_service/src/api/middleware/mod.rs"
  - "services/document_storage_service/src/api.rs"
  - "services/document_storage_service/src/api/threads/edit_thread.rs"
  - "services/document_storage_service/src/api/threads.rs"
  - "services/document_storage_service/src/api/user_document_view_location.rs"
  - "services/document_storage_service/src/outbound/entity_mutation.rs"
severity: user-facing
source: written
---

# fix(dss): authorize document and thread routes before checking existence

[#670](https://github.com/macro-inc/macro-internal/pull/670).

## Symptom

Public document routes answered 404 for an id with no document and 401 for an
existing one, to a caller with no credential, so anyone could tell which ids
exist. `PATCH /threads/{thread_id}` answered 500 for a missing thread and 401
for an existing one, and wrote the thread's share permission and owner grant
before authenticating anyone.

## Root cause

Existence was checked in route middleware (`ensure_document_exists` in
`macro_middleware` and in `documents_inbound`'s router, `ensure_thread_exists`),
and Axum runs route middleware before the handler's extractors, where
authentication and access happen. The middleware's own 404 or 500 answered
first. The thread middleware also did get-or-create writes, and unwrapped the
thread id as a UUID on that path.

## Fix

Public routes no longer answer "not found" before authorizing. When the
document is missing, `entity_access_inbound::missing_document` authenticates
the request and asks the access service as `DocumentAccessExtractor` would, and
answers what an existing document the caller can't open would: a rejected
credential's rejection, an account manager's scope refusal for a plain
document, otherwise 401. Internal callers still get 404. DSS
uses its own middleware for this; the documents router's middleware does the
same, and routes that authenticate in the handler (snapshot upload, text
comments) check existence after authorizing. Copy checks source access before
the creation principal. The deleted-document check now runs after the access
lookup, so a caller without access can't tell a deleted document from a
private one. The thread route drops its middleware: the handler authorizes
the owner, then creates the share permission only when sharing changes, and
parses the thread id without panicking.

## How it was found

Code reading of route layering in document storage.

## Prevention

`entity_access_inbound` tests assert a missing document answers anonymous,
signed-in, rejected-credential, bot and account-manager callers byte for byte as a private one,
and reveals it only to internal callers; another asserts deleted and private
documents answer alike. `documents_inbound` router tests assert the same for
document routes, copy, text comments and snapshot upload. A middleware that
answers before the handler authenticates is now documented as internal-only
on `ensure_document_exists::handler` and `ensure_thread_exists::handler`.

## Prior art

- [postmortems/2026/2026-11-20-pr11531-bound-git-processes-close-the-existence-oracle.md](2026-11-20-pr11531-bound-git-processes-close-the-existence-oracle.md):
  repository failures answered differently before and after authentication;
  same class of existence oracle, fixed by normalizing unauthorized answers.
- [postmortems/2026/2026-12-08-pr432-retire-documents-the-server-no-longer-has.md](2026-12-08-pr432-retire-documents-the-server-no-longer-has.md):
  the web app already treats 401 and 403 on a document's access read like 404
  when retiring a document, so the new 401 for a missing one keeps that working.

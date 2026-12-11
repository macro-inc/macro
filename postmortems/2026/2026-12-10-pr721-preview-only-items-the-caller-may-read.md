---
pr: 721
title: "fix(access): preview only items the caller may read"
date: 2026-12-10
area: "access"
crates:
  - "entity_access_core"
  - "entity_access_inbound"
  - "document_storage_service"
  - "agent_harness_service"
  - "macro_db_client"
  - "folder_core"
  - "folder_inbound"
  - "folder_outbound"
paths:
  - ".sqlx/query-0a98076ae0ee8aa572e7a73b97a4c7fb8a88979a966df92c698b295b8e3e28e0.json"
  - ".sqlx/query-459f452f7069c7c587f0894fc7dca749b68d522255f51845cde57626dbaa3fa2.json"
  - ".sqlx/query-9f6efc932ff31efe0572f0cfe96487507b5127895bd4b1daf968bee083ab2680.json"
  - ".sqlx/query-a6a4e0ff9e58245b17775200258b2d2773d8b0dd1305edb98aa17c3d9d0fd760.json"
  - "apps/web/src/lib/service-clients/service-cognition/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/entities/access/entity_access/core/AGENTS.md"
  - "crates/entities/access/entity_access/core/src/lib.rs"
  - "crates/entities/access/entity_access/core/src/preview.rs"
  - "crates/entities/access/entity_access/core/src/preview/test.rs"
  - "crates/entities/access/entity_access/inbound/AGENTS.md"
  - "crates/entities/access/entity_access/inbound/src/lib.rs"
  - "crates/entities/access/entity_access/inbound/src/preview.rs"
  - "crates/entities/access/entity_access/inbound/src/preview/test.rs"
  - "crates/macro_db/macro_db_client/src/chat/preview.rs"
  - "crates/macro_db/macro_db_client/src/chat/preview/test.rs"
  - "crates/projects/folder/core/src/ports.rs"
  - "crates/projects/folder/core/src/service.rs"
  - "crates/projects/folder/core/src/service/tests.rs"
  - "crates/projects/folder/inbound/src/axum_router/get_batch_preview.rs"
  - "crates/projects/folder/inbound/src/axum_router/tests.rs"
  - "crates/projects/folder/outbound/src/pg_project_repo.rs"
  - "crates/projects/folder/outbound/src/pg_project_repo/tests.rs"
  - "docs/guides/add-entity.md"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/initiatives/initiative.ts"
  - "packages/sdk/src/entities/tasks/namespace.ts"
  - "packages/sdk/src/entities/tasks/task.ts"
  - "packages/sdk/tests/tasks.test.ts"
  - "postmortems/2026/2026-12-10-pr721-preview-only-items-the-caller-may-read.md"
  - "services/agent_harness_service/src/cognition/api/preview/get_batch_preview.rs"
  - "services/agent_harness_service/src/cognition/api/preview/get_batch_preview/test.rs"
  - "services/document_storage_service/src/api/documents/get_batch_preview.rs"
  - "services/document_storage_service/src/api/documents/get_batch_preview/test.rs"
severity: user-facing
source: written
---

# fix(access): preview only items the caller may read

[#721](https://github.com/macro-inc/macro-internal/pull/721).

## Symptom

The batch preview routes for documents, chats and projects answered any
caller, including one with no credential, with the name, owner and type of
every id that existed. A caller holding ids could learn which existed and who
owned them without being able to open them.

## Root cause

The three handlers mapped every row their preview query found to `access`.
The wire types already had `no_access`, but nothing produced it: the routes
take an optional credential and never checked it against the item. The chat
and project queries also ignored the trash, so a trashed item still previewed
to anyone, and a project's `path` named every folder above it to anyone who
could preview it.

## Fix

`entity_access_core::preview::viewable_preview_ids` decides, per found item,
whether the caller may read it: an internal service with no acting user reads
all, a signed-in caller reads what they own or can view (documents in one
batched check), and a caller with no credential reads only items public by
link. Each route returns `no_access` for the rest. A caller with no credential
also gets `no_access` for missing ids, so the route no longer tells them which
ids exist. The chat and project preview queries now hide a trashed item from
all but its owner, as the document preview query already did. A caller with
no credential gets a public project's `path` as the project alone; a
signed-in reader who does not own it still sees the folder names, which a
follow-up cuts at the first folder they can't read. Each route refuses a
request naming more than 100 ids before any lookup, since a found item can
cost an access query; the SDK's `Task.summaries` now sends 100 ids per request.

## How it was found

Review of no-credential requests to the preview routes.

## Prevention

Route tests for documents and chats seed owned, shared, public, private,
trashed and missing items, and the project route test owned, shared, public,
private and missing ones; each pins what an anonymous caller, a signed-in
caller and an internal service get back, the project `path` included. A
repository test pins that a trashed project previews only to its owner. Each
route has a test for the 100-id cap, and an SDK test pins that
`Task.summaries` sends at most 100 ids per request. Unit tests pin the policy
in `entity_access_core::preview`.

## Prior art

- #11272 scoped trashed document previews to their owner; the preview query
  still applied no access rule.
- #12803 serves the app when the page-title lookup (an anonymous document
  preview) is slow; that lookup now gets `no_access` for private documents and
  falls back to the default title.

---
pr: 687
title: "fix(documents): stop link shares opening starter documents whose ids can be worked out"
date: 2026-12-10
area: "documents"
crates:
  - "document_storage_service"
  - "document_storage_rpc"
  - "entity_access_outbound"
  - "messages_outbound"
  - "macro_db_client"
  - "authentication_service"
  - "web"
  - "sdk"
paths:
  - ".sqlx/query-02d5afde0428f116f9c78230a8caaffec82d2b0f965ad8ac7c5dafeec6b5b1d8.json"
  - ".sqlx/query-15b501ff3b8e305bd26dc995516b253483d9adcc7c8a4918de445177fea438d0.json"
  - ".sqlx/query-27c0e22e3cf6cc6997a7fb13a2584af18f670e82b5d872a4593a519aa8edb76f.json"
  - ".sqlx/query-2ab0532413543abb226189fae098f94fe187021dd046ccc0953ed87aa6bc1d5f.json"
  - ".sqlx/query-2d41ee345f786e4dcce96192e3ecaf07e0768974f2abd92116bd5e96623937cf.json"
  - ".sqlx/query-468b1e44bb9fa8936a4f8e2aebd841b91252f85ebcd45aaf48a6ca5733d6888b.json"
  - ".sqlx/query-5ba617ab8f62ae512689495373985944f36894441ad99f1bdb73913b3eb37099.json"
  - ".sqlx/query-62d15e0108eef038a7a372f2350f8ccdae9f901b1c0e662c69b9e982a5dea5c8.json"
  - ".sqlx/query-653de8579afe241b5c7a2240d1183e8310de72bd64765b5fc7606fd19198cd3f.json"
  - ".sqlx/query-7cc8950ab406c851b5818373bc5e63f452256c366a49e7b58a0e707b9d938ac9.json"
  - ".sqlx/query-97cece44dbf859191b631ee7b925b9666d61916e8bb3bc1cd513f94f9c089bf4.json"
  - ".sqlx/query-c54d4dd51fe681cfb823b9f930ea6e9c33d5588d5a6e88e0cbb796dc97a5230e.json"
  - ".sqlx/query-dbc12eeb7f25f40893cd043a158d3612ce6c240f546777c11ffa575d43b8c6cd.json"
  - ".sqlx/query-f10a4b6c3dd3209882b7befac73142a4675d37dfc20812dcf75c7f44d91a2b08.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/starterDocumentsResponse.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/clients/services/document_storage_rpc/proto/document_storage/v1/internal.proto"
  - "crates/clients/services/document_storage_rpc/src/client.rs"
  - "crates/clients/services/document_storage_rpc/src/lib.rs"
  - "crates/clients/services/document_storage_rpc/src/server.rs"
  - "crates/clients/services/document_storage_rpc/src/test.rs"
  - "crates/comms/messages/outbound/src/pg_discussion_context.rs"
  - "crates/comms/messages/outbound/src/pg_message_repo/test.rs"
  - "crates/entities/access/entity_access/fixtures/documents_access.sql"
  - "crates/entities/access/entity_access/outbound/AGENTS.md"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/document_access.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/document_access/documents_access.sql"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/document_access/test.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/test/documents_access.rs"
  - "crates/macro_db/macro_db_client/migrations/20261210141746_document_id_is_guessable.sql"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "postmortems/2026/2026-12-10-pr687-stop-link-shares-on-guessable-starter-document-ids.md"
  - "services/authentication_service/src/api/webhooks/user/create_user_webhook.rs"
  - "services/authentication_service/src/outbound/team_owned_entity_cleanup/test.rs"
  - "services/document_storage_service/src/api/documents.rs"
  - "services/document_storage_service/src/api/documents/get_starter_docs.rs"
  - "services/document_storage_service/src/api/swagger.rs"
  - "services/document_storage_service/src/rpc.rs"
  - "services/document_storage_service/src/rpc/starter_docs.rs"
  - "services/document_storage_service/src/rpc/starter_docs/test.rs"
severity: user-facing
source: written
---

# fix(documents): stop link shares opening starter documents whose ids can be worked out

[#687](https://github.com/macro-inc/macro-internal/pull/687).

## Symptom

A starter document's id could be computed from its owner's user id, and an
older starter document carried a public edit link. So a caller holding only an
account's address could open and edit that account's starter documents,
signed in or not.

## Root cause

`starter_doc_id` derived each id as UUIDv5 over `"<user id>:<document name>"`
under a constant namespace, to keep the starter-document RPC idempotent across
retries. User ids are `macro|<address>`, so the id was no secret, and access
checks treat a link share as open to anyone who has the id. The derivation
assumed ids are secret; link sharing assumed the same, and nothing tied the two
together.

## Fix

- New starter documents derive their ids from a random seed the auth service
  makes once per signup and sends with every retry (`id_seed`), so retries stay
  idempotent and nobody can compute an id. A caller that sends no seed gets a
  fresh one per call.
- `document_id_is_guessable(id, owner)` recognises the old derivation. Single,
  batch and explain document access, a discussion attachment's parent, and a
  mention's discussion context and grant honour no link share (public or team)
  on such a document. Owners and explicit grants keep access; no stored sharing
  changes.
- `GET /documents/starter_docs`, unused by the app, computed the old ids and is
  removed, with its generated web and SDK clients.

## How it was found

Reported to the team, then confirmed by reading the id derivation and the
document access checks.

## Prevention

`queries/document_access/test.rs` checks every old starter name for an
anonymous caller, a signed-in stranger, a team member and a discussion
attachment, and that owners, grants and other UUIDv5 ids keep their access. The
batch fixture and `test/documents_access.rs` hold the batch path to the same
answers. `pg_message_repo/test.rs` checks a mention grants nothing through such
a link, and the RPC and starter-docs tests check ids come only from the seed.

## Prior art

- #6571 (starter guide tag mentions, preserve user): made starter-document
  retries idempotent through the derived ids this replaces.
- #11317 (keep personal workspace imports owner-only): the same class, link
  defaults opening items their owner never meant to share.
- #14031 (team-less items start link-off): link sharing defaults for new items.
- #1200 (anonymous public link paths): the anonymous access path these checks
  now refuse for guessable ids.

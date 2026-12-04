---
pr: 6339
title: "fix(documents): record a created document's mentions so References finds it"
date: 2026-09-14
area: "documents"
crates:
  - "channels"
  - "comms_db_client"
  - "document_storage_service"
  - "documents"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-235e8cd97b37c00ee58d9eb468ec4fba328d2e134496915eeb6e2fc1f420eec3.json"
  - ".sqlx/query-8e79c2b1ccfeacc66703adc9e342120cb8bf19ff928b35f90735924e2e2d801f.json"
  - "Cargo.lock"
  - "crates/channels/src/outbound/pg_channels_repo.rs"
  - "crates/channels/src/outbound/pg_channels_repo/tests.rs"
  - "crates/comms_db_client/src/entity_mentions/create_entity_mentions.rs"
  - "crates/comms_db_client/src/entity_mentions/create_entity_mentions/test.rs"
  - "crates/comms_db_client/src/entity_mentions/mod.rs"
  - "crates/documents/Cargo.toml"
  - "crates/documents/src/domain/create.rs"
  - "crates/documents/src/domain/create/test.rs"
  - "crates/documents/src/domain/ports.rs"
  - "crates/documents/src/domain/ports/mentions.rs"
  - "crates/documents/src/inbound/axum_router.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/documents/src/inbound/toolset.rs"
  - "crates/documents/src/outbound.rs"
  - "crates/documents/src/outbound/mention_tracker.rs"
  - "services/document_storage_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(documents): record a created document's mentions so References finds it

[#6339](https://github.com/macro-inc/macro/pull/6339), merged 2026-09-14.

## Symptom

Creating a task from an email left the email's References card empty.

References reads `comms_attachments` and `comms_entity_mentions`, and nothing wrote a row tying the task to the email. The task body *does* render the email inline (a lexical mention node parsed out of the seeded markdown), which is why the link looked one-way rather than absent.

The web editor tracks mentions as they are inserted interactively — `trackMention` → `POST /channels/mentions` — but every caller of that is an editor event. Content that exists *before* its document does never passes through it:

- `EmailBlockAdapter` seeds the task composer with a `blockName: "email"` document-mention node.
- `CreateTaskRequest` has no `mentions` field to carry a tracked list, unlike `PostMessageRequest` on the channel path — which is exactly why channel → task announcements already work and email → task never did.

So the hole is wider than the email seed: **no `@`-mention typed into the task composer body was ever tracked**, seeded or hand-typed, because `mentionHandlers` gates on a `blockId` the composer does not supply.

## Root cause

_not recorded_

## Fix

`DocumentCreator::create_markdown_text` now hands its markdown to a new `DocumentMentionTrackingPort` after the document survives finalization. That covers every markdown subtype — task, note, snippet, skill — not just the email seed.

Extraction goes through lexical-service `/mentions`, which owns the markdown-to-entity mapping. A `blockName: "email"` node becomes entity type `thread`, which is already what `ReferencedShareItemType::from_raw` accepts for an email thread, so no new spelling is introduced and the existing read query matches unchanged.

Deliberate choices, each with a reason:

- **Placed after the finalize/rollback branch**, so a document that gets cleaned up leaves no references behind.
- **Awaited, not spawned.** Callers open the mentioned entity's References immediately after creating; a spawned write races that read. The lexical round trip is already paid in the same block by `initialize_existing_markdown`.
- **Best-effort.** Failures log and continue: mentions are supplementary, the read side tolerates their absence, and a lexical or MacroDB hiccup must not fail document creation. This mirrors how channel messages treat the same write.
- **No-op tracker for the toolset**, which builds its creator from service clients with no MacroDB pool. AI-tool-created documents track no mentions — unchanged from today, not a regression.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/channels/src/outbound/pg_channels_repo/tests.rs`
- `crates/documents/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_

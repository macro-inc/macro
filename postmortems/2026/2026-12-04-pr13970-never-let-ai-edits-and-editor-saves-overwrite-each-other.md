---
pr: 13970
title: "fix(pptx): never let AI edits and editor saves overwrite each other"
date: 2026-12-04
area: "pptx"
crates:
  - "documents"
  - "macro_db_client"
  - "document_storage_service"
  - "web"
  - "sdk"
paths:
  - "apps/web/src/features/block-pptx/browser-test/README.md"
  - "apps/web/src/features/block-pptx/browser-test/collab-fixture.tsx"
  - "apps/web/src/features/block-pptx/browser-test/collaboration.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/browser-test/fixture.tsx"
  - "apps/web/src/features/block-pptx/browser-test/sync-server.ts"
  - "apps/web/src/features/block-pptx/context/pptx-editor-context.tsx"
  - "apps/web/src/features/block-pptx/core/stored-version.test.ts"
  - "apps/web/src/features/block-pptx/core/stored-version.ts"
  - "apps/web/src/features/block-pptx/pptx-block.tsx"
  - "apps/web/src/features/block-pptx/primitives/create-master-view.test.ts"
  - "apps/web/src/features/block-pptx/primitives/create-presentation-session.test.ts"
  - "apps/web/src/features/block-pptx/primitives/create-presentation-session.ts"
  - "apps/web/src/features/block-pptx/queries/presentation-engine.ts"
  - "apps/web/src/features/block-pptx/queries/presentation-file.ts"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/documents/src/domain/presentation.rs"
  - "crates/documents/src/domain/presentation/test.rs"
  - "crates/documents/src/inbound/axum_router.rs"
  - "crates/documents/src/inbound/axum_router/presentation.rs"
  - "crates/documents/src/inbound/axum_router/tests/presentation.rs"
  - "crates/documents/src/outbound/s3_document_files.rs"
  - "crates/macro_db_client/src/document/mod.rs"
  - "crates/macro_db_client/src/document/save_document_if_latest.rs"
  - "crates/macro_db_client/src/document/save_document_if_latest/test.rs"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "services/document_storage_service/src/api/swagger.rs"
  - "crates/documents/AGENTS.md"
severity: user-facing
source: written
---

# fix(pptx): never let AI edits and editor saves overwrite each other

[#13970](https://github.com/macro-inc/macro/pull/13970), merged 2026-12-04.

## Symptom

An AI edit to a PowerPoint deck (the EditPresentation tool or `POST
/documents/{id}/presentation/edits`) could disappear. The plainest case needs
no race: an agent edits a deck while nobody has it open, the next person opens
it, does not see the edit, and their first autosave drops it for good. An open
editor's autosave and an AI edit could also overwrite each other.

## Root cause

A deck has two stores: the stored file (document versions) and the live copy
(Loro maps on the sync service). Editors read the live copy and autosave the
whole file through `simple_save`; AI edits read and write the file only. A file
version reached the live copy only when the browser tab whose AI chat ran the
tool announced it, so an edit by an agent, another tab or with the deck closed
never did, and the next save of the live copy overwrote it. Neither writer
named the version it was based on, so each overwrote versions stored since its
read.

## Fix

Every write of the stored file is conditional on the version it was based on:
`macro_db_client::document::save_document_if_latest` records a version only
while the expected one is still the latest (under the document row lock the
storage service already takes), stamping it after the latest version so
readers, which order by `createdAt`, find it. AI edits retry read → apply → write up to three
times on a conflict; the editor saves through the new `PUT
/documents/{id}/presentation/file?expectedVersion=n`, which answers `409` with
the latest version. The live copy records the highest stored version it holds
(`pptxFile` map), and an editor brings the changes of any newer version into it
when it opens the deck, when its save is refused, and when told of an AI edit,
then saves on top of it. A live copy from before this change has no record of
its base version, so it adopts the version it is opened with (the old
behaviour); an agent's edit already stranded in such a copy is not recovered.

## How it was found

Code reading of the save and AI edit paths while reviewing how collaboration
and AI edits interact.

## Prevention

A domain test that failed before the fix (an edit never overwrites a version saved after its read; it gives
up after three conflicts; a stale save is refused), sqlx tests that two saves
based on one version store only one and that a save that waited for the lock
is the version readers find latest, route tests for `200`/`409`, session unit
tests for the conflict → catch up → save order, and two collaboration browser
tests (an agent's edit made while the deck was closed, and one an open editor
was not told about).

## Prior art

- #8890 (`2026-10-27-pr8890-let-agents-read-and-edit-word-files-nobody-has.md`): Word documents had the same "AI edit with no editor open" gap; it was fixed by seeding and editing the live copy. Presentations cannot do that yet: the sync service's document API caps a state at 4 MiB, below most decks with pictures.
- #7710 (`2026-10-07-pr7710-await-sync-service-init-when-finalizing-markdown.md`): seeding a live copy must be awaited and a lost seeding race treated as success.

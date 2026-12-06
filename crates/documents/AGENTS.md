# documents

Document lifecycle and content storage, the AI document tools and their SDK
routes, and file-type services (Canvas, spreadsheets, presentations, Word,
Illustrator, Photoshop). `src/lib.rs` maps which Cargo feature gates each
module; features compose non-trivially (`ai_tools` pulls in `outbound`).

## Checks

- `cargo test -p documents --all-features` (a migrated local MacroDB, and Redis
  at `REDIS_URL` for editing-session tests).
- `just -f crates/documents/justfile check` (all-features `cargo check`).

## Gotchas

- Every statement that writes `"contentState"` also writes `"contentFailure"`
  (NULL unless failed), or the DB check rejects it.
- Markdown write-backs take text and revision from one `/{id}/markdown` read
  and commit only at that revision (409 otherwise).
- Edit routes answer 502 when a worker edit may have partly applied; never
  spawn the AI-edit worker call, so a client disconnect drops it.
- Word rooms are written (`word_document/seed.rs`) and read through
  `docx_engine::collab::loro`, which mirrors the web's `docx-loro.ts`.
- With the owner's `docx-live-export` flag on, Word readers read the room
  (`domain/docx_live.rs`): `/export` through `DocxLiveCopy`, copies (not of an
  earlier version) and `get_document_text`. Flag off, no room, or a room nobody
  seeded: the upload, as before. Search still indexes the upload's PDF.
- `pg_released_attachments.rs` and `import_copies::trash_copy` mirror
  `soft_delete_document`; keep all three in step. New file-version writers take
  `save_document`'s row lock. Link attachments only via
  `link_live_document_email`, whose lock orders the link against the drain.
- Wire `DocumentAudience` wherever sharing can change, so `document.updated`
  names users who lost access.
- Scoped agent sessions can't change sharing (`refuse_sharing`); creating or
  moving a document into a folder calls `project_grants::refuse_filing(_in)` in
  the transaction that writes `projectId`.
- Imports keep source dates with `NewDocumentMetadata::builder(..)
  .created_at(..).updated_at(..)`; folders widen to them.
- Content-location backfills (`src/bin/backfill_markdown_content_location.rs`,
  `justfile` recipes) dry-run by default; a prod apply needs typed
  confirmation.
- The orphaned email attachment scan
  (`src/bin/enqueue_orphaned_email_attachments.rs`) runs in production only
  after the released-attachment drain and bounded trash expiry ship. Dry-run
  first with an absolute `--state-file`; keep its probe outside the `OFFSET 0`
  fence or stale statistics read every Source row.
- Realtime sync is `services/sync_service`; discussion comments are the
  `messages` toolset (only the mark-placing `CommentOnText` lives here).
- Presentation slide previews are best effort: a render or storage failure
  never fails `EditPresentation`, whose edit is already applied. Renders are
  stored through `RenderedImageStore` as `presentation-{id}-…` and read back
  only by that prefix, so `GET /{id}/presentation/renders/{file_id}` serves
  that deck's renders alone.

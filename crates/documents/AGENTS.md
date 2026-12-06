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
  earlier version), `get_document_text` and email PDFs (`live_word_pdf`, via
  the convert service). Flag off, no room, or a room nobody
  seeded: the upload, as before. Search reads the room via `live_word_blocks`.
- `pg_released_attachments.rs` and `import_copies::trash_copy` mirror
  `soft_delete_document`; keep all three in step. New file-version writers take
  `save_document`'s row lock. Link attachments only via
  `link_live_document_email`, whose lock orders the link against the drain.
- Presentation writes are conditional on the version read
  (`save_document_if_latest`); a newer version means retry or 409, never overwrite.
- Wire `DocumentAudience` wherever sharing can change, so `document.updated`
  names users who lost access.
- Scoped agent sessions can't change sharing (`refuse_sharing`); creating or
  moving a document into a folder calls `project_grants::refuse_filing(_in)` in
  the transaction that writes `projectId`.
- Imports keep source dates (`NewDocumentMetadata::builder(..).created_at(..).updated_at(..)`); folders widen to them.
- Content-location backfills (`src/bin/backfill_markdown_content_location.rs`,
  `justfile` recipes) dry-run by default; a prod apply needs typed
  confirmation.
- The orphaned email attachment scan
  (`src/bin/enqueue_orphaned_email_attachments.rs`) runs in production only
  after the released-attachment drain and bounded trash expiry ship. Dry-run
  first with an absolute `--state-file`; keep its probe outside the `OFFSET 0`
  fence or stale statistics read every Source row.
- Realtime sync is `services/sync_service`; discussion comments are the
  `messages` toolset (only the mark-placing `CommentOnText` lives here); it and the text-comment route keep `MessageError`'s 503 with `Retry-After: 1`.

# documents

Document lifecycle/content storage, AI document tools and SDK routes, and
file-type services (Canvas, spreadsheets, presentations, Word, Illustrator,
Photoshop). Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md).

## Checks

- `cargo test -p documents_core -p documents_inbound -p documents_outbound -p documents_cli --all-features` (a migrated local MacroDB, and Redis
  at `REDIS_URL` for editing-session tests).
- `just -f crates/documents/documents/justfile check` (all-features `cargo check`).

## Gotchas

- Set `DocumentUpdatedMetadata.is_task` from document context; keep old-event fallback.
- Default omitted Status to Not Started; failed Status writes fail creation and run cleanup. Optional properties stay best-effort.
- Every statement that writes `"contentState"` also writes `"contentFailure"`
  (NULL unless failed), or the DB check rejects it.
- Markdown write-backs take text and revision from one `/{id}/markdown` read
  and commit only at that revision (409 otherwise).
- Edit routes answer 502 when a worker edit may have partly applied; never
  spawn the AI-edit worker call, so a client disconnect drops it.
- Word rooms share `docx_engine::collab::loro` and the web's `docx-loro.ts`.
- With owner `docx-live-export` and a seeded room, Word exports, copies, text
  and email PDFs read the room via `DocxLiveCopy` (`core/src/docx_live.rs`);
  otherwise read the upload. Search indexes the uploaded PDF.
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
- Content-location backfills (`cli/src/bin/backfill_markdown_content_location.rs`,
  `justfile` recipes) dry-run by default; a prod apply needs typed
  confirmation.
- The orphaned email attachment scan
  (`cli/src/bin/enqueue_orphaned_email_attachments.rs`) runs in production only
  after the released-attachment drain and bounded trash expiry ship. Dry-run
  first with an absolute `--state-file`; keep its probe outside the `OFFSET 0`
  fence or stale statistics read every Source row.
- Realtime sync is `services/sync_service`; discussion comments are the
  `messages` toolset (only the mark-placing `CommentOnText` lives here).

# documents

Document lifecycle/content storage, AI document tools and SDK routes, and
file-type services (Canvas, spreadsheets, presentations, Word, Illustrator,
Photoshop). Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md).

## Checks

- `just rust-test -p documents_core -p documents_inbound -p documents_outbound -p documents_cli --all-features` (a migrated local MacroDB, and Redis
  at `REDIS_URL` for editing-session tests).
- `just -f crates/documents/documents/justfile check` (all-features `cargo check`).

## Gotchas

- Use [artifact-specific creation](../artifacts/AGENTS.md) for artifacts.
- Set `DocumentUpdatedMetadata.is_task` from document context; keep old-event fallback.
- Every statement that writes `"contentState"` also writes `"contentFailure"`
  (NULL unless failed), or the DB check rejects it.
- Markdown write-backs take text and revision from one `/{id}/markdown` read
  and commit only at that revision (409 otherwise).
- Edit routes answer 502 when a worker edit may have partly applied; never
  spawn the AI-edit worker call, so a client disconnect drops it.
- Word rooms use `docx_engine::collab` v3 + `opcAssets` (delegated through
  `word_core` and `office_runtime`); `/export`, `get_document_text`,
  `live_word_pdf`, `word_document`, and `live-word-blocks` read/upgrade rooms
  through `office_runtime`. Copies (not of an earlier version) copy the live
  room when present.
- `pg_released_attachments.rs` and `import_copies::trash_copy` mirror
  `soft_delete_document`; keep all three in step. New file-version writers take
  `save_document`'s row lock. Link attachments only via
  `link_live_document_email`, whose lock orders the link against the drain.
- Presentation edits go only through the live room (`ports::LivePresentationStore`,
  office_runtime's CAS loop); decks without a room are read from the v0 upload, never written.
- Wire `DocumentAudience` wherever sharing can change, so `document.updated`
  names users who lost access.
- Scoped agent sessions can't change sharing (`refuse_sharing`); creating or
  moving a document into a folder calls `project_grants::refuse_filing(_in)` in
  the transaction that writes `projectId`.
- Imports keep source dates (`NewDocumentMetadata::builder(..).created_at(..).updated_at(..)`); folders widen to them.
- [Markdown backfill](cli/AGENTS.md) uses environment-specific Just recipes.
- Run the [orphaned email attachment scan](cli/AGENTS.md#orphaned-email-attachment-scan)
  in production after the released-attachment drain and bounded trash expiry
  ship. Keep the scan's property definition check outside the `OFFSET 0` fence
  or stale statistics read every Source row.
- Realtime sync is `services/sync_service`; discussion comments are the
  `messages` toolset (only the mark-placing `CommentOnText` lives here).

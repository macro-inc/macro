# documents

## What it is

The core of the Documents feature: document lifecycle and content storage, the
AI document tools and their SDK routes, and file-type services (Canvas,
spreadsheets, presentations, Word, Illustrator, Photoshop).

## Start here

- `src/lib.rs`: the hexagonal layout and which Cargo feature gates each module.
- `src/domain/service.rs` + `src/domain/ports.rs`: orchestration and ports.
- `src/domain/content.rs`: content storage model and the `contentState`
  lifecycle (`unknown`, `pending`, `ready`, `failed`).
- `src/inbound/toolset.rs`: one submodule per AI document tool;
  `src/inbound/axum_router.rs`: the HTTP surface, SDK routes included.
- `src/domain/markdown_body.rs`, `src/domain/ai_edit.rs`, `src/domain/canvas.rs`,
  `src/domain/word_document.rs`: content reads and edits per file type.
- `src/domain/released_attachments.rs`: trashing documents whose email is gone.

## Scope

- Not here: realtime content sync → `services/sync_service`; the Lexical editor
  and markdown nodes → `packages/lexical-core`; discussion comments → the
  `messages` toolset (only the mark-placing `CommentOnText` lives here).

## Boundaries

- Depends on (feature-gated): `entity_access`, `ai_engine`/`ai_toolset`/
  `ai_billing`, `pptx_engine`/`psd_engine`, `lexical_client`, `macro_db_client`.
- Used by: `ai_tools`, `agent_harness`, `soup_realtime`, `memory`, `projects`,
  `skills`, `github`; check callers before changing a port signature.

## Recipes

- Add an AI document tool: module under `src/inbound/toolset/` → wire it in
  `src/inbound/toolset.rs` → register it where `crates/ai_tools` assembles tools.
- Add a route: domain method in `src/domain/service.rs` →
  `src/inbound/axum_router.rs` → `src/domain/ports.rs` for new capabilities.
- Change content storage: `src/domain/content.rs` → `src/outbound/markdown_init.rs`
  → `src/bin/backfill_markdown_content_location.rs` for existing documents
  (`justfile` recipes; dry run by default, prod apply needs typed confirmation).
- Import with source dates: `NewDocumentMetadata::builder(..).created_at(..)
  .updated_at(..)`; folders widen to them (`extend_project_dates`).

## Checks

- `cargo test -p documents --all-features` (`SQLX_OFFLINE` unset; a migrated
  local MacroDB, and Redis at `REDIS_URL` for editing-session tests).
- `just -f crates/documents/justfile check` (all-features `cargo check`).

## Gotchas

- Features compose non-trivially (`inbound` pulls in `axum`; `ai_tools` pulls
  in `outbound`); check `Cargo.toml` `[features]` before assuming a module builds.
- Every statement that writes `"contentState"` also writes `"contentFailure"`
  (NULL unless failed), or the DB check rejects it.
- Markdown write-backs take text and revision from one `/{id}/markdown` read
  and commit only at that revision (409 otherwise).
- Edit routes answer 502 when a worker edit may have partly applied; never
  spawn the AI-edit worker call, so a client disconnect drops it.
- `src/domain/word_document/seed.rs` mirrors `writeCollabState` in
  `apps/web/src/features/block-write/core/docx-loro.ts`; change both together.
- `src/outbound/pg_released_attachments.rs` and `import_copies::trash_copy`
  mirror `soft_delete_document` (keep all three in step; new file-version
  writers must take `save_document`'s row lock). Link attachments only via
  `link_live_document_email`, whose lock orders the link against the drain.
- Wire `DocumentAudience` wherever sharing can change, so `document.updated`
  names users who lost access.
- Scoped agent sessions can't change sharing (`refuse_sharing`); creating or
  moving a document into a folder calls `project_grants::refuse_filing(_in)`
  in the transaction that writes `projectId`.
- The orphaned email attachment scan
  (`src/bin/enqueue_orphaned_email_attachments.rs`) runs in production only
  after the released-attachment drain and bounded trash expiry ship. Dry run
  first with an absolute `--state-file`; keep its probe outside the `OFFSET 0`
  fence or stale statistics read every Source row.

## Related

- Rules: `.agents/rules/rust/architecture.md` · `.agents/rules/rust/db.md`
- Skill: `collab-surface-core`

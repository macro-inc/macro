# documents

## What it is

The core of the Documents feature: document CRUD, content storage, AI
editing/tools, and file-type-specific services (spreadsheets, presentations,
word docs, Illustrator/Photoshop files).

## Start here

- `core/src/lib.rs`, `inbound/src/lib.rs` and `outbound/src/lib.rs`: module maps.
- `core/src/service.rs` + `core/src/ports.rs`: orchestration and the ports
  adapters implement.
- `core/src/service/lifecycle.rs`: `DocumentLifecycleReads` supplies physical
  existence/trash facts to trusted imports through the owning repository port.
  Missing rows are false; read failures propagate. No viewer or content access.
- `core/src/service/upload_ready.rs`: `DocumentUploadReadyService`, behind
  DSS's internal `POST /internal/documents/{id}/upload-ready`, marks a document
  ready as soon as its uploader asks, once object storage holds the object at
  the version its upload was signed for, by the upload finalizer's rule
  (`upload_alone_makes_ready`). Markdown and Word stay with the finalizer.
- `core/src/content.rs`: document content storage model (markdown vs legacy
  Office formats, S3 locations) and lifecycle: `unknown`, `pending`, `ready`,
  or `failed` with a `failure` reason (`"contentFailure"`, set exactly when
  `"contentState"` is `failed`, which a DB check enforces). Every statement
  that writes `"contentState"` writes `"contentFailure"` too (NULL unless
  failed), or the check rejects it on a failed row: `set_document_content`,
  `mark_document_uploaded`, `ready_imported_document`, the markdown backfill,
  `macro_db_client::docx_unzip::update_uploaded_status` and seed_cli.
- `core/src/docx_export.rs`: DOCX export readiness policy; empty parts mean
  extraction is pending, unless the unzip step kept the original upload of a
  file without Word parts: then that is the export. A document with neither,
  older than the upload bucket's one-day expiry (`UPLOAD_RETENTION`), is
  `Unavailable` (404). Its entry point requires a checked
  document receipt.
- Native Canvas creation follows markdown: metadata → canonical shared snapshot →
  ready SyncService content, with compensation on failure. `create_canvas` and
  CreateDocument with empty Canvas content need no browser initialization.
- `core/src/canvas.rs`: permission-scoped Canvas read/render/edit workflows, native
  type checks, actor-bearing tokens, AI admission and per-model metering.
  `ReadCanvas`/`RenderCanvas` are view-scoped; `ApplyCanvasEdits` applies
  precise revision-checked SDK batches without a nested model, while `EditCanvas`
  delegates design work. Both use edit receipts and live scene
  deltas, never whole-file saves. Render output includes native media plus an
  immutable revision, crop/object mapping and actual DOM text bounds.
- `core/src/word_document.rs`: Word tools read and edit the DOCX live copy
  through the editing worker. A DOCX nobody has opened yet is seeded first from
  its stored parts (`S3DocumentFiles`), in the editor's exact Loro shape
  (`word_document/seed.rs`, mirroring the web `writeCollabState`); keep the
  two in step.
- `inbound/src/toolset.rs`: one submodule per AI document tool (`create_document`,
  `edit_document`, `word_document`, `spreadsheet`, `presentation`, ...).
- `core/src/adapters.rs`: `DocumentAdapters`, the adapters the routes and tools
  go through, a type parameter of `DocumentRouterState` and
  `DocumentToolContext`; `outbound/src/adapters.rs` (`ClientDocumentAdapters`)
  is the production set over the lexical and sync clients.
- `inbound/src/axum_router.rs`: the HTTP surface; `axum_router/get_text.rs`
  serves `/text-content` through `core/src/text.rs`. Native Markdown comes
  from live collaborative storage, not the legacy S3 export, in the same
  internal format as `/{id}/markdown`. A write-back still takes its text and
  revision from one `/{id}/markdown` read (`contentWithRevision`), so it can't
  overwrite a change made after the text was read.
- `axum_router/appearance.rs` edits ordinary Markdown/snippet appearance through
  Edit receipts with atomic attributed history; copies and metadata reads retain
  overrides without changing content dates.
- `core/src/ai_edit.rs`: SDK editing of markdown documents and tasks by
  instructions. `POST /{id}/ai-edit` runs EditDocument's `AiEditingService`
  (admission, models, metering) with a token minted like EditDocument's: 422
  `edit_refused` is the worker's clarification, 502 `edit_failed` may have
  partly applied, and a client disconnect drops the worker call (never spawn
  it).
- `inbound/src/axum_router/canvas.rs`: the SDK's canvas routes,
  `POST /{id}/canvas/{scene,render,edits,ai-edit}`, over `CanvasService` with
  `CanvasRouteDeps`. Calls run as `CanvasCaller` (the acting user, plus the bot
  as token actor). `edits` answers 409 `revision_conflict` and 422
  `edit_rejected` when nothing committed, 502 `edit_failed` when it may have;
  `render` stores the PNG through the `CanvasImageStore` port (DSS adapter:
  `services/document_storage_service/src/outbound/canvas_images.rs`).
- `inbound/src/axum_router/spreadsheet.rs`: SDK spreadsheets over the
  spreadsheet tools' `SpreadsheetService`: `POST /create_spreadsheet` and
  `POST /{id}/spreadsheet/read|calculate|edits`. Their tokens name the
  receipt's user and bot (`SpreadsheetCaller::Receipt`); the tools name the
  agent (`SpreadsheetCaller::Agent`). Worker 400/413 map to 400, 409 to a
  revision conflict, and anything else to 502 (an edit may have saved).
  `POST /{id}/spreadsheet/ai-edit` runs `SpreadsheetAiEditService`
  (`core/src/spreadsheet/instructions.rs`): admission, the worker's writer model,
  and metering of its usage for every outcome; 422 refused, 409 conflict, 500
  failed unsaved, 502 may have saved.
- `axum_router/presentation.rs`, `word_document.rs`, `design_files.rs`: the
  presentation, Word, design, Photoshop and Illustrator tools over HTTP
  (`/{id}/presentation`, `/word`, `/design`, `/photoshop`, `/illustrator`),
  calling the same domain services with the same receipts. Word routes need
  an acting user; a bot caller's id rides in the worker token as the actor.
  Caller-fixable failures (`PresentationError`, `WordDocumentRejected`, the
  readers' errors) are 400s.
- `core/src/markdown_body.rs`: `GET`/`PUT /{id}/markdown`, the SDK's
  `contentWithRevision`/`setContent`. The worker's `POST /markdown` reads the
  body with sync-service's revision and commits a write only at the revision
  the caller read (409 `revision_conflict` otherwise). No model, no billing.
- `core/src/text_comment.rs`: a comment thread anchored to quoted text, shared
  by the `CommentOnText` tool and `POST /{id}/comments/text` (the SDK's
  `Document.commentOnText`). Markdown places the mark first and removes it if
  the post fails; 422 `quote_not_placed` is an ambiguous or missing quote. Word
  posts with the quote for the editor to place.
- `axum_router/upload_file.rs`: `POST /upload` takes a file's raw bytes (25 MiB)
  and runs UploadFile's `DocumentCreator::upload_file`, minting the project
  receipt from the caller like the tool. It exists for clients that cannot PUT
  to presigned storage URLs, such as code mode's sandbox.

## Scope

- Copying a legacy Canvas preserves its JSON seed and live sync room. Native
  Canvas copies use the room and retain the SyncService content location. Failed
  copies compensate destination storage and sync artifacts before
  removing the new document rows, logging cleanup failures independently.
- Owns: document lifecycle (create/rename/purge/upgrade), content storage and
  markdown backfill, comments, AI-editing tools, and file-type domain services
  (spreadsheet, presentation, word, illustrator, photoshop).
- Not here: realtime collaborative sync of document content → sync-service;
  the lexical markdown node/editor implementation → `packages/lexical-core`;
  Discussion comments, replies and thread state on any entity → the `messages`
  toolset (this crate keeps only `CommentOnText`, the inline comment that
  places a mark).

## Boundaries

- `documents_core` owns models, ports, receipts-based policy and orchestration;
  other split families are reached through their actual core contracts.
- `documents_inbound` owns `DocumentRejection<E>` and HTTP mapping. Helpers
  and service ports keep the original domain errors.
- `documents_outbound::clients` wraps existing sync/lexical handles for the
  document ports; wrap clients before constructing services or initializers.
- `CloudFrontConfig.signing_mode` is supplied by the host. The outbound mode
  adapter reads local-AWS configuration per call; timestamps and batch
  signing retain their existing behavior.
- Depends on (feature-gated): `entity_access`/`entity_registry` (permissions),
  `illustrator_engine`/`ai_toolset`/`ai_billing`/`ai_usage` (AI tools), `pptx_engine`/
  `psd_engine` (file formats), `lexical_client` (sync-service calls),
  `comms_db_client` (create/purge adapters), `macro_db_client` (purge/backfill).
- Used by: `agent_tools`, `agent_harness`, `webhook`, `soup_realtime_inbound`, `memory`,
  `projects`, `skills`, `github` — this crate's service and toolset are widely
  reused; check callers before changing a port signature.

## Recipes

- Add an AI document tool: new module under `inbound/src/toolset/` → wire it
  into `inbound/src/toolset.rs` → register it where `agent_tools`/`crates/ai/agent_tools`
  assembles the toolset.
- Add a document route: `core/src/service.rs` (new domain method) →
  `inbound/src/axum_router.rs` → `core/src/ports.rs` if it needs a new
  outbound capability.
- Create tasks with explicit title pins by passing property definition IDs through `MarkdownSubtype::Task`; `MarkdownInitializationOptions` carries optional pins across the domain ports, leaving omitted pins implicit and preserving explicit empty lists.
- Persist explicitly pinned empty fields as task-owned null assignments so every authorized task viewer can resolve them.
- Replay-safe task creation uses `DocumentCreator::create_task_replay_safe` with a caller-supplied ID and serialized attempts. It validates existing task ownership and subtype, awaits durable snapshot persistence even with a detached initializer, strictly applies values and blank pins, then marks content ready; ready retries never rewrite task edits.
- Create a document from a Notion page: `DocumentCreator::create_notion_markdown`
  (`core/src/create.rs`) with a `NotionMarkdown` (`core/src/notion_markdown.rs`);
  lexical-service converts it through `MarkdownInitializationPort::initialize_existing_notion`
  and returns the Macro markdown that mention tracking reads. If the import
  supplied a source last-edited time, its one-time ready transition persists
  that time. Normal edits continue to advance the document timestamp.
- Set creation-time link access with the canonical
  `permissions_types::share_permission::InitialLinkShare` (re-exported from
  `domain::models`); `NewDocumentMetadata::builder(..).initial_link_share(Off)`
  selects `Exact(Off)` before the document row is inserted.
- Let an import publish its own copy in the import's transaction: create it
  with `create_markdown_text_pending` / `create_file_pending` (content stored,
  left Pending, never cleaned up on failure), then call
  `documents_outbound::import_copies`: `publish_pending`,
  `hold_ready`, `trash_copy`, `exists` and `existing` take the caller's
  open transaction, so they are the last lock it takes, and change only the
  owner's untrashed document (`publish_pending` only a Pending or Unknown one, clearing `"contentFailure"`; a failed one stays failed). They are the only `"Document"`
  statements another crate runs. `trash_copy` never deletes: it moves a
  file to its owner's trash with the writes of `soft_delete_document`
  (keep the two, and `pg_released_attachments::trash`, in step), only
  while it proves the file untouched: it takes the row lock
  `save_document` takes before adding a version, then requires the name
  and folder the import gave it and one version made from the bytes whose
  `content_sha` (`documents_core::content::content_sha`) the import
  recorded. It never trashes a Doc (sync-service
  can edit its body while the row is Pending). The trash's expiry purges
  a trashed copy like any trashed document. Keep any new way to add or
  replace a file version under that row lock. Other crates' tests seed
  and read such copies through `import_copies::test_support` (feature
  `import_copies_test_support` of `documents_outbound`, dev-dependencies only): `save_version`
  saves through `save_document`, `highlight` through the PDF annotation
  writer, `restore` through the document restore.
- Create a document with its source's dates (an import): set
  `NewDocumentMetadata::builder(..).created_at(..).updated_at(..)`. Its folder
  and every folder above it then widen to those dates (`extend_project_dates`)
  instead of being marked updated now.
- Change content storage/markdown lifecycle: `core/src/content.rs` →
  `outbound/src/s3_markdown_source.rs` / `outbound/src/markdown_init.rs` →
  `cli/src/bin/backfill_markdown_content_location.rs` if existing documents need
  migrating (run via `just backfill_markdown_content_location_dev` from this
  crate's `justfile`).
- Queue email attachments that lost their links before the released-attachment
  queue existed: `cli/src/bin/enqueue_orphaned_email_attachments.rs` over
  `core/src/released_attachments/orphans.rs`; see
  [Orphaned email attachment scan](#orphaned-email-attachment-scan).

Appearance writes use `activity_core::AppearanceUpdate` in the repository transaction;
realtime appearance events do not re-ingest history.

## Checks

- Run `cargo test -p documents_core --all-features` for domain policy/service cases.
- Run `cargo test -p documents_inbound --all-features` for HTTP/tool boundaries.
- Run `cargo test -p documents_outbound --all-features` with `SQLX_OFFLINE`
  unset and a separately owned migrated MacroDB and Redis endpoint.
- Check the core, adapter packages and backfill binaries in `documents_cli`;
  `just -f crates/documents/documents/justfile check` checks each layer.

## Gotchas

- Features compose non-trivially (`inbound` pulls in `axum` and
  `document_create_adapters`; `ai_tools` pulls in `outbound` and `ports`) —
  check `Cargo.toml`'s `[features]` block before assuming a module compiles
  standalone.
- The markdown backfill binary defaults to dry-run; the `_apply`/prod `just`
  recipes require a typed confirmation before writing.
- `core/src/released_attachments.rs` trashes email attachments whose mail is
  gone, draining `released_email_attachment_documents` (filled by a trigger
  when a statement deletes a document's `document_email` rows) in batches of
  500, at most 20 batches per round. Its repository
  (`outbound/src/pg_released_attachments.rs`) restates
  `PgDocumentRepo::soft_delete_document`'s writes set-based; change the two
  together, and keep its adoption checks (folder, grant or sharing change, an
  `edited` activity from `edit_document`, a second version without PDF
  modification data, a placeable added, changed or removed in the PDF
  viewer, PDF annotation, comment thread) in step with any new way to file,
  share or edit a document. Opening is not adopting: the PDF viewer saves a
  version holding only its modification data on the first open by anyone who
  can edit, so a version alone proves nothing. A document with no link left
  is trashed, or kept as it is when adopted or already in the Trash. Each
  batch publishes one `document.email_attachments_released` event naming its
  trashed and kept documents; Soup realtime removes the trashed ones from open
  lists, as for the documents of a trashed folder, and nothing else reacts
  per document.
  Link an existing document to an attachment with
  `create::link_live_document_email`: its key-share lock orders the link with
  the drain's `FOR UPDATE`, so a document the drain trashed after a reuse
  lookup is never linked. The orphan scan (`released_attachments/orphans.rs`)
  previews the drain through the same `classify` query; keep it shared.
- A sharing change or a move to another folder reads the document's audience
  uncached (`DocumentAudience`, set with `DocumentServiceImpl::with_audience`)
  before and after the write and
  names the users it left out on `document.updated` (`lost_access`), so Soup
  realtime removes the document from their lists. Wire it wherever sharing can
  change (DSS, the AI tool context, the agent harness); a failed read never
  fails the write.
- `edit_document.rs` refuses a share permission change from a scoped agent
  session (`agent_correlation::context::refuse_sharing`, 403); a new sharing
  field that isn't a grant joins that check. Grants are checked where they are
  written (`entity_access_db_utils::scoped_grants`); creating or moving a
  document into a folder calls `project_grants::refuse_filing(_in)` in the
  transaction that writes `projectId`, because the folder's grants are
  inherited after commit; a document whose id isn't a UUID calls
  `project_grants::refuse_unregistered_filing` instead, before the write.
  Under such a scope a task defaults to unshared but
  keeps its team number (`CreateTaskRequest::share_with_team`).

## Orphaned email attachment scan

`enqueue_orphaned_email_attachments` finds documents that lost their email link
before the released-attachment queue existed: a live document whose Source
property names an email thread, with no `document_email` row. It queues them in
`released_email_attachment_documents`, so the drain's checks trash or keep each
one as they do a document released today.

- Run it only once #10948 (the queue and its drain) and #10942 (bounded trash
  expiry) are both in the production release. Without the drain the queue only
  grows; without bounded expiry, everything it trashes comes due for purge in
  the same few hours 30 days later.
- The rollout's coordinator runs it, through this crate's `just` recipes, with
  an absolute `--state-file` path.
- Dry run first (`enqueue_orphaned_email_attachments_prod`; it refuses
  `--apply`). It writes only the state file and reports the orphans by cause
  (mailbox gone, mailbox connected again after the import, thread gone,
  message gone, attachment replaced) and what the drain would do with them:
  trash, keep as adopted, keep as already in the Trash, or skip as linked
  again. Then run `enqueue_orphaned_email_attachments_prod_apply` with a new
  state file.
- Only a Source the import wrote counts: the import inserts Source and
  Recipients in one statement and never updates them, so the Source row's
  `created_at` equals the Recipients row's and its `updated_at` its own
  `created_at`. Anyone who can edit a document can set its Source to a thread
  by hand (the properties panel, the SDK's `setProperty` and its MCP tool, the
  agent's `SetEntityProperty`), one property per statement; those documents
  are counted as `source_not_from_import` and never queued. The document's
  creation time can't tell the two apart: a backfilled import is dated by its
  mail.
- Rate: on average at most `--per-second` (default 100) orphans are queued a
  second; a page's orphans go in one insert and the scan then waits out their
  share. It waits while more than `--max-queue-depth` (default 10,000, one
  drain round) are queued. The drain runs a round of 20 batches of 500 per
  notification and one a minute without any, so 10,000 a minute is its floor
  even if notifications are lost; 100 a second is 6,000 a minute and leaves
  the rest of each round to documents released by mail deleted now. The scan
  notifies once per 500 queued, so its rounds drain whole batches: each batch
  publishes one `document.email_attachments_released` event, which Soup
  realtime turns into one removal per trashed document in open lists.
- Resume: the cursor and counts are saved to the state file after every page;
  rerun with the same file to continue. `--after <entity id>` starts elsewhere
  with fresh counts. A state file belongs to one mode, dry run or `--apply`.
  Any error stops the scan with its last cursor printed; nothing retries. A
  rerun is safe: queuing skips documents already queued, a trashed document is
  no longer an orphan, and only adopted ones are queued again, to be kept again.
- A page reads `--page-size` (default 500) `entity_properties` rows through
  `idx_entity_properties_entity_id`, then probes each entity in them by
  `(entity_id, entity_type)` and picks its Source row outside an `OFFSET 0`
  fence. A range over the window, or a probe naming the definition, lets stale
  statistics read every Source row through
  `idx_entity_properties_property_definition_id`. Each page is one
  `document.orphaned_attachments.page` span with its cursor and counts, and a
  progress line is logged every 30 seconds; an applied scan's line also has
  `queued_per_minute` since the previous line and the `queue.depth` it last
  read, to tune `--per-second` between runs (stop it, rerun with the same
  state file and a new rate). A page is about ten round trips
  to the database, which dominate from outside AWS; a larger `--page-size`
  (at most 2,000, so a page read from disk stays well inside its 10 s
  statement timeout) shortens a dry run.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md` ·
  Skill: `collab-surface-core`

- Signed document grants carry agent correlation into Sync; editor deduplication and activity debounce include the invocation ID.

Notion markdown initialization carries page-local database occurrence targets
through `core/src/notion_markdown.rs` to lexical-service. Keep UUIDs typed inside
this domain and stringify them only at the outbound HTTP boundary; database
sharing is independent of a document containing a card.

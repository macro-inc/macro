# documents_core

Document models, receipts-based access policy, lifecycle services, content workflows and their ports. Family guide: [`documents`](../AGENTS.md).

## Map

- `activity`: Event-to-activity mappings for this domain.
- `adapters`: The adapters the document routes and tools go through.
- `ai_edit`: Edits of markdown documents by instructions, for HTTP callers.
- `ai_editing`: Permission-scoped AI editing, admission, and existing per-model metering.
- `branch_name`: Branch name construction for task documents.
- `canvas`: Permission-scoped live Canvas reading and AI editing.
- `comments`: A document's comment threads, read through the shared message service.
- `content`: Document content lifecycle API shapes and domain policy.
- `docx_export`: Export an uploaded Word document only after its extracted parts are ready.
- `entity_mutation`: Unified entity-mutation capability impls.
- `events`: Kafka event models for the `macro.documents` topic.
- `markdown_backfill`: Domain service for backfilling markdown content lifecycle from sync-service state.
- `markdown_body`: Revision-checked reads and writes of a markdown document's body.
- `create`: Backend-owned document creation orchestration.
- also: `starter`, `upload_finalize`, `legacy_office_upgrade`, `models`, `notion_markdown`, `permission_token`, `response`, `skill_description`, `text_comment`, `spreadsheet`, `word_document`, `presentation`, `design`, `photoshop`, `illustrator`, `ports`, `released_attachments`, `service`, `purge`, `text`

## Boundaries

- Other split families are consumed through their core modules; preserve
  the same nominal receipts, billing admission errors and event types.
- `DocumentUrlSigningMode` supplies the per-call signing decision; the host
  wires its adapter through `CloudFrontConfig`. Existing clocks stay here.
- Enable `schema` for OpenAPI models used by HTTP adapters. `ai_tools`
  enables it for tool payloads.
- Service tests use their owning port mocks, never real HTTP clients.
- Suppress inherited link defaults for unshared tasks; preserve explicit link choices and project grants.

## Checks

- `cargo test -p documents_core --all-features`
- Check with defaults disabled and with `service`, `schema`, and `ai_tools`
  enabled individually when changing feature wiring.

---
pr: 6571
title: "Fix starter guide tag mentions and preserve user edits on retries"
date: 2026-09-17
area: "unknown"
crates:
  - "document_storage_service"
  - "documents"
  - "properties"
paths:
  - "crates/documents/src/domain.rs"
  - "crates/documents/src/domain/starter.rs"
  - "crates/documents/src/domain/starter/test.rs"
  - "crates/properties/src/domain/model.rs"
  - "crates/properties/src/domain/ports.rs"
  - "crates/properties/src/domain/service.rs"
  - "crates/properties/src/domain/service_impl.rs"
  - "crates/properties/src/domain/service_impl/options.rs"
  - "crates/properties/src/domain/test.rs"
  - "crates/properties/src/outbound/options_test.rs"
  - "crates/properties/src/outbound/properties_pg_repo.rs"
  - "crates/properties/src/outbound/property_option_queries.rs"
  - "docs/AGENT_GUIDE/login.md"
  - "services/document_storage_service/src/api/documents/initialize_starter_docs.rs"
  - "services/document_storage_service/src/api/documents/template/macro_how_to_guide.md"
severity: user-facing
source: backfilled
---

# Fix starter guide tag mentions and preserve user edits on retries

[#6571](https://github.com/macro-inc/macro/pull/6571), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The “Macro how to guide” shows its `docs` example as an inline mention of the personal tag applied to the starter documents. The Markdown template contains the `<m-tag>` markup, with real tag IDs substituted during initialization.

Starter seeding now preserves user edits and handles partial failures:
- Set task priority only through initial creation properties, preserving the normal assignee/status defaults. Creation conflicts repair tags without resetting priority.
- Attempt each tag before creating the next document, but continue after failures. Favorite and announce available content before returning an error for the existing signup retry loop. If tag resolution fails, create the independent tasks and defer the guide until its mention can contain valid IDs.
- Resolve options through the properties service using database uniqueness to converge on one ID during concurrent creation. Preserve existing metadata, publish creation events only for the winner, and propagate unrelated errors.

Creation/tagging sequencing lives in the document domain; property validation and ownership remain in the properties service, with conflict recovery in its PostgreSQL adapter. Existing documents are not rewritten. Recovery remains bounded by the existing three signup attempts; this does not introduce a durable retry worker.

Validation:
- Four new properties tests passed, including live-Postgres concurrency and non-duplicate error cases.
- Two starter-domain regression tests passed for partial failures, tag repair, and edited-priority preservation.
- Twelve existing property-option tests passed.
- All 28 document-storage service tests passed.
- `just check` and `git diff --check` passed.
- A live signup/browser flow was not exercised against the updated backend.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/properties/src/outbound/options_test.rs`

## Prior art

_not recorded_

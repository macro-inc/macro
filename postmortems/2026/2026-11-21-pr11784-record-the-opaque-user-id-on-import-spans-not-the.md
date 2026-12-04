---
pr: 11784
title: "fix(import): record the opaque user id on import spans, not the email"
date: 2026-11-21
area: "import"
crates:
  - "import"
paths:
  - "Cargo.lock"
  - "crates/import/Cargo.toml"
  - "crates/import/src/domain/service.rs"
  - "crates/import/src/domain/service/notion_workspace.rs"
  - "crates/import/src/domain/service/workspace/run.rs"
  - "crates/import/src/inbound/axum_router.rs"
  - "crates/import/src/inbound/axum_router/ledger.rs"
  - "crates/import/src/inbound/axum_router/test.rs"
  - "crates/import/src/inbound/toolset.rs"
  - "crates/import/src/inbound/toolset/import_from_notion.rs"
  - "crates/import/src/outbound/pg_import_repo.rs"
  - "crates/import/src/outbound/pg_import_repo/notion_run.rs"
  - "crates/import/src/outbound/pg_import_repo/plan.rs"
  - "deny.toml"
severity: user-facing
source: enriched
---

# fix(import): record the opaque user id on import spans, not the email

[#11784](https://github.com/macro-inc/macro/pull/11784), merged 2026-11-21.

## Symptom

Import traces could contain the user's email address as a span field.

## Root cause

Import routes and tools recorded an email-derived user ID and some repository instrumentation included raw user arguments.

## Fix

Record the opaque identity ID in the import routes. Skip email-derived IDs where no opaque ID is in scope and replace document names and raw properties with counts in `finalize_document`.

## How it was found

_not recorded_

## Prevention

`crates/import/src/inbound/axum_router/test.rs` captures discovery spans and asserts the opaque ID is present and email addresses are absent.

## Prior art

None found.

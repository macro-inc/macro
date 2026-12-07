---
pr: 10628
title: "fix(import): check entity access before recording an import"
date: 2026-11-16
area: "import"
crates:
  - "ai_tools"
  - "import"
  - "slack_integration"
paths:
  - ".sqlx/query-0c125a3561d0ff2a87eaebd144cf7c8a7fceba9451ce80979817f5d6da327d13.json"
  - "crates/ai_tools/src/import_channels/test.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/ai_tools/src/tool_context/test.rs"
  - "crates/import/AGENTS.md"
  - "crates/import/src/domain/ports.rs"
  - "crates/import/src/domain/service.rs"
  - "crates/import/src/domain/service/slack/test.rs"
  - "crates/import/src/domain/service/test/admission.rs"
  - "crates/import/src/domain/service/workspace/run/test.rs"
  - "crates/import/src/inbound/axum_router/ledger.rs"
  - "crates/import/src/outbound/pg_import_repo.rs"
  - "crates/import/src/outbound/pg_import_repo/test.rs"
  - "crates/slack_integration/src/outbound/import_ledger.rs"
severity: user-facing
source: enriched
---

# fix(import): check entity access before recording an import

[#10628](https://github.com/macro-inc/macro/pull/10628), merged 2026-11-16.

## Symptom

Recording an import could accept an entity the caller could not view or overwrite a ledger entry for an import still running.

## Root cause

`record_imported` did not obtain an entity view check. Its ledger upsert could replace an `importing` row.

## Fix

The import service checks view access for the source's entity type and returns a forbidden result when access is absent. The repository preserves running entries and returns a conflict for those requests.

## How it was found

_not recorded_

## Prevention

`crates/import/src/domain/service/test/admission.rs` covers admission, and `crates/ai_tools/src/tool_context/test.rs` covers source-to-entity mapping.

## Prior art

None found.

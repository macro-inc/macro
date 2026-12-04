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
source: backfilled
---

# fix(import): check entity access before recording an import

[#10628](https://github.com/macro-inc/macro/pull/10628), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Recording an import (the CreateImportEntity tool and the `macro.imports` SDK route) wrote whatever entity id the caller named into their import ledger without checking they could see that entity. It could also overwrite a ledger row that a running import was still copying.

## Fix

- `record_imported` asks the entity creator whether the caller can view the entity, using the same view-receipt check other entity writes use (Linear, Jira and Notion as documents, Slack as a channel). The SDK route answers 403 when the caller can't see it. If the check itself fails, the route answers 500 and logs the cause.
- The ledger upsert no longer touches `importing` rows; recording over one returns `ImportRunning` (409).
- Tests cover both refusals and the allowed path at the domain, repository and source-mapping levels.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

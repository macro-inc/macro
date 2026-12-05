---
pr: 9192
title: "fix(github): publish task status changes from PRs and credit the merger"
date: 2026-10-30
area: "github"
crates:
  - "ai_tools"
  - "document_storage_service"
  - "documents"
  - "github"
  - "properties"
paths:
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/documents/src/domain/ports.rs"
  - "crates/documents/src/domain/ports/test.rs"
  - "crates/documents/src/domain/service.rs"
  - "crates/documents/src/domain/service/tests.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/documents/src/inbound/toolset/edit_document/test.rs"
  - "crates/github/src/domain/service/sync.rs"
  - "crates/github/src/domain/service/sync/handle_comment.rs"
  - "crates/github/src/domain/service/sync/handle_pr.rs"
  - "crates/github/src/domain/service/sync/notify_pr.rs"
  - "crates/github/src/domain/service/sync/test.rs"
  - "crates/properties/README.md"
  - "services/document_storage_service/src/api/context.rs"
severity: user-facing
source: enriched
---

# fix(github): publish task status changes from PRs and credit the merger

[#9192](https://github.com/macro-inc/macro/pull/9192), merged 2026-10-30.

## Symptom

Task status changes from linked pull requests did not appear in activity or trigger status-change routines, and live consumers missed them.

## Root cause

The sync path wrote `system_properties` directly without a property event. Its internal receipt also lacked the human actor required by routine triggers.

## Fix

`DocumentService::update_task_status` carries the credited linked user, and the task property adapter publishes through the property service when the value changes. It credits a user via an edit receipt when that user can edit the task.

## How it was found

_not recorded_

## Prevention

`crates/documents/src/domain/ports/test.rs`, `crates/documents/src/domain/service/tests.rs`, and `crates/github/src/domain/service/sync/test.rs` add or update credited status-change coverage.

## Prior art

None found.

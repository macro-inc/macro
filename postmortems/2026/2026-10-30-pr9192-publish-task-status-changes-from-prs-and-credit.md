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
source: backfilled
---

# fix(github): publish task status changes from PRs and credit the merger

[#9192](https://github.com/macro-inc/macro/pull/9192), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

When a linked pull request is opened, edited, commented on, merged, or closed, the GitHub integration sets the task's Status with a direct SQL update in `system_properties`. That write publishes nothing to `macro.properties`, so every consumer of `entity_property.updated` misses it: a routine watching `task.status_changed` never runs when a merge completes a task, the activity timeline has no entry, and search indexing and Soup's live updates don't see the change.

Publishing alone isn't enough for routines. The sync writes with an internal receipt, so the event would carry no actor, and routine triggers drop unattributed changes: they only accept direct human actions, so agents and automations can't trigger routines in a loop.

## Fix

```
before  webhook ─► GithubSyncService ─► DocumentService::update_task_status
                   ─► TaskPropertiesPort ─► system_properties (SQL UPDATE, no event)

after   webhook ─► GithubSyncService ── webhook sender's linked Macro user
                   ─► DocumentService::update_task_status(receipt, credited_user)
                   ─► TaskPropertiesPort
                        status unchanged? ─► stop
                        credited_task_edit_receipt: can the user edit the task?
                          yes ─► user's receipt      no ─► internal receipt
                   ─► PropertiesService::set_entity_property ─► macro.properties
```

The webhook sender is the person whose GitHub action caused the change; for a merge, the person who merged. The sync already resolves senders to Macro users for PR notifications, and the status write reuses that resolution (the first linked user).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/documents/src/domain/service/tests.rs`
- `crates/documents/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_

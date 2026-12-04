---
pr: 6049
title: "fix(activity): attribute signup defaults and support channel to system"
date: 2026-09-03
area: "activity"
crates:
  - "ai_tools"
  - "authentication_service"
  - "channels"
  - "document_storage_service"
  - "documents"
  - "github"
  - "properties"
  - "sdk"
  - "search_processing_service"
  - "web"
  - "webhook"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/channels/src/domain/activity.rs"
  - "crates/channels/src/domain/activity/test.rs"
  - "crates/channels/src/domain/broker_events.rs"
  - "crates/channels/src/domain/broker_events/test.rs"
  - "crates/channels/src/domain/events.rs"
  - "crates/channels/src/domain/ports.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
  - "crates/channels/src/domain/side_effects.rs"
  - "crates/channels/src/domain/side_effects/test.rs"
  - "crates/documents/src/domain/create.rs"
  - "crates/documents/src/domain/ports.rs"
  - "crates/documents/src/domain/ports/create.rs"
  - "crates/documents/src/domain/service.rs"
  - "crates/documents/src/domain/service/tests.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/documents/src/inbound/toolset/edit_document/test.rs"
  - "crates/github/Cargo.toml"
  - "crates/github/src/domain/service/sync/test.rs"
  - "crates/properties/src/domain/activity/test.rs"
  - "crates/webhook/src/domain/ingestion/test.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "services/authentication_service/src/api/webhooks/user/create_user_webhook.rs"
  - "services/document_storage_service/src/api/context.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: backfilled
---

# fix(activity): attribute signup defaults and support channel to system

[#6049](https://github.com/macro-inc/macro/pull/6049), merged 2026-09-03.

## Symptom

_not recorded_

## Root cause

After #5850, starter-doc **create** events and later priority/tag writes show as Automation. A brand-new account still attributes these signup writes to **You**:

- default **Status** (`Not Started`) and **Assignees** on the three starter tasks
- **Created** `# Macro Support x …`

Those writes happen on task create (`handle_task_properties`) and support-channel create. Both still used a user identity for activity, so the feed lied about who acted.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/documents/src/domain/service/tests.rs`
- `crates/documents/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_

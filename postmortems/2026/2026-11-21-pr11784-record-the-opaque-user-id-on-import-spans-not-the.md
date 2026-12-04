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
source: backfilled
---

# fix(import): record the opaque user id on import spans, not the email

[#11784](https://github.com/macro-inc/macro/pull/11784), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

Import spans recorded the user's email: route spans as `user_id = macro_user_id`, tool spans as the tool request's user id, repository and workspace-import spans through an unskipped `user` argument or an explicit `%user` field. Spans must carry opaque ids only.

## Fix

- The `/import/*` route spans (`axum_router.rs`, `axum_router/ledger.rs`) record `fusionauth_user_id` (the FusionAuth UUID from the user context), the field `email_service` already uses.
- The import tool spans (`toolset.rs`, `toolset/import_from_notion.rs`) drop the user field: `ai_toolset::RequestContext` carries no opaque user id.
- Every instrumented function in `crates/import` that takes the user id skips it, and the explicit user fields on `workspace_import.plan`, `write_plan` and `workspace_import.adopt` are dropped (no opaque id is in scope there).
- `finalize_document` records property and tag counts instead of the page's name and property values.
- A test installs a span-capture layer around the Slack discovery route and asserts the recorded user field is the FusionAuth id and that no span field holds the email.

Live Tempo check not run: no traced local stack available; covered by the span-capture test, which asserts the recorded user_id is the FusionAuth id and no field holds an email.

The span-capture test fails against the old route attribute (`fields(user_id = %user.authorization.user.macro_user_id)` on `discover_handler`) and passes with this change.

Follow-up, not in this change: about 70 span fields outside import still record `macro_user_id` (ai_billing, documents, onboarding, github, projects, connection_gateway, agent_harness_service, document_storage_service, authentication_service).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

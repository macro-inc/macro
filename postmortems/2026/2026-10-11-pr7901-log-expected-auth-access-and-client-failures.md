---
pr: 7901
title: "fix(observability): log expected auth, access and client failures below error"
date: 2026-10-11
area: "observability"
crates:
  - "ai_projections"
  - "authentication_service"
  - "connection_gateway"
  - "email_db_client"
  - "email_service"
  - "entity_access"
  - "macro_authorization"
  - "models_pagination"
  - "src"
  - "unfurl"
  - "unfurl_service"
paths:
  - "Cargo.lock"
  - "crates/ai_projections/src/inbound/axum_router/upsert_projection.rs"
  - "crates/email_db_client/src/messages/delete.rs"
  - "crates/email_db_client/src/messages/test.rs"
  - "crates/email_db_client/src/threads/update/test.rs"
  - "crates/entity_access/src/domain/service.rs"
  - "crates/entity_access/src/inbound/axum_extractors/agent_session.rs"
  - "crates/entity_access/src/inbound/axum_extractors/call.rs"
  - "crates/entity_access/src/inbound/axum_extractors/channel.rs"
  - "crates/entity_access/src/inbound/axum_extractors/chat.rs"
  - "crates/entity_access/src/inbound/axum_extractors/database.rs"
  - "crates/entity_access/src/inbound/axum_extractors/document.rs"
  - "crates/entity_access/src/inbound/axum_extractors/entity_body.rs"
  - "crates/entity_access/src/inbound/axum_extractors/entity_permission.rs"
  - "crates/entity_access/src/inbound/axum_extractors/foreign_entity.rs"
  - "crates/entity_access/src/inbound/axum_extractors/form.rs"
  - "crates/entity_access/src/inbound/axum_extractors/history.rs"
  - "crates/entity_access/src/inbound/axum_extractors/initiative.rs"
  - "crates/entity_access/src/inbound/axum_extractors/pin.rs"
  - "crates/entity_access/src/inbound/axum_extractors/project.rs"
  - "crates/entity_access/src/inbound/axum_extractors/reminder.rs"
  - "crates/entity_access/src/inbound/axum_extractors/scheduled_action.rs"
  - "crates/entity_access/src/inbound/axum_extractors/team.rs"
  - "crates/entity_access/src/inbound/axum_extractors/thread.rs"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "crates/macro_authorization/Cargo.toml"
  - "crates/macro_authorization/src/domain/service.rs"
  - "crates/macro_authorization/src/domain/user_api_key_authorizer.rs"
  - "crates/macro_authorization/src/inbound/axum.rs"
  - "crates/macro_authorization/src/inbound/axum/bot.rs"
  - "crates/macro_authorization/src/inbound/axum/harness.rs"
  - "crates/macro_authorization/src/inbound/axum/internal.rs"
  - "crates/macro_authorization/src/inbound/axum/test.rs"
  - "crates/macro_authorization/src/inbound/axum/user.rs"
  - "crates/macro_authorization/src/inbound/axum/user_api_key.rs"
  - "crates/macro_authorization/src/outbound/macro_auth.rs"
  - "crates/models_pagination/src/axum.rs"
  - "crates/unfurl/src/domain/service.rs"
  - "crates/unfurl/src/outbound/reqwest_fetcher.rs"
  - "services/authentication_service/src/api/jwt/refresh.rs"
  - "services/connection_gateway/Cargo.toml"
  - "services/connection_gateway/src/api/connection/messages.rs"
  - "services/email_service/src/api/email/drafts/delete.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/delete_message.rs"
  - "services/unfurl_service/src/api/proxy.rs"
  - "services/unfurl_service/src/unfurl.rs"
severity: user-facing
source: enriched
---

# fix(observability): log expected auth, access and client failures below error

[#7901](https://github.com/macro-inc/macro/pull/7901), merged 2026-10-11.

## Symptom

Routine expired credentials, access denials, dropped sockets, and duplicate email deletions generated error logs that obscured service faults.

## Root cause

Several Rust layers logged expected client failures at ERROR. Email deletion also treated a row already removed by another sync as a failure.

## Fix

Lower expected cases to appropriate levels and remove redundant reporting across service layers. In `email_db_client/src/messages/delete.rs`, return an explicit `AlreadyDeleted` outcome when no row is deleted.

## How it was found

The PR body reports roughly half a million weekly ERROR entries for the identified conditions.

## Prevention

`email_db_client/src/messages/test.rs` covers repeated deletion. `threads/update/test.rs` checks the new deletion result, and `macro_authorization/src/inbound/axum/test.rs` covers authorization behavior.

## Prior art

None found.

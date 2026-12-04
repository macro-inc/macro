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
source: backfilled
---

# fix(observability): log expected auth, access and client failures below error

[#7901](https://github.com/macro-inc/macro/pull/7901), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- New test `authorization_failures_log_at_the_level_of_their_cause` installs a `tracing_subscriber` layer that records event levels. It asserts exactly one event per rejection, at the expected level: expired → INFO, invalid bearer → WARN, invalid internal key → WARN, forbidden bot → WARN, unavailable bot lookup → ERROR, unavailable API key lookup → ERROR. I confirmed it fails when expired tokens log at ERROR again.
- New test `delete_message_reports_already_deleted_message` deletes the same message twice and asserts `Deleted { .. }` then `AlreadyDeleted`. The existing delete tests are updated to the typed outcome.
- `cargo test` (live Postgres, `SQLX_OFFLINE` unset) passes for `macro_authorization` (112), `email_db_client` (270), `entity_access` (564), `email_service` (127), `authentication_service` (197), `connection_gateway`, `unfurl`, `unfurl_service`, `models_pagination` and `ai_projections`.
- `cargo clippy --all-features -- -D warnings -D clippy::disallowed_methods` is clean on all ten packages. `just check` and `cargo run -p xtask --locked -- deps --check` pass.

## Prior art

_not recorded_

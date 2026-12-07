---
pr: 10941
title: "fix(auth): refuse routine-signed tokens on person-only routes"
date: 2026-11-16
area: "auth"
crates:
  - "agent_code_mode"
  - "agent_harness"
  - "agent_harness_service"
  - "agent_session"
  - "bots"
  - "calendar_events"
  - "call"
  - "channels"
  - "chat"
  - "code_execution"
  - "contacts"
  - "crm"
  - "databases"
  - "databases_sql"
  - "documents"
  - "email"
  - "email_service"
  - "entity_access"
  - "entity_registry"
  - "external_chat"
  - "forms"
  - "macro_authorization"
  - "projects"
  - "properties"
  - "scheduled_action"
  - "search_service"
  - "suggestion_generation"
  - "suggestions"
  - "webhook"
  - "whatsapp_linked"
paths:
  - "crates/agent_code_mode/AGENTS.md"
  - "crates/agent_code_mode/src/inbound/axum_router.rs"
  - "crates/agent_code_mode/src/inbound/axum_router/test.rs"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/inbound/runtime_gateway/test.rs"
  - "crates/agent_harness/src/inbound/tool_approvals.rs"
  - "crates/agent_harness/src/inbound/tool_approvals/test.rs"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/agent_session/src/inbound/coding_agents/test.rs"
  - "crates/agent_session/src/inbound/routine_sessions/test.rs"
  - "crates/bots/src/inbound/axum_router/tests.rs"
  - "crates/bots/src/inbound/channel_webhook_router/tests.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/mutation_router/test.rs"
  - "crates/call/src/inbound/axum_router.rs"
  - "crates/call/src/inbound/axum_router/meetings.rs"
  - "crates/channels/src/inbound/axum_router/test.rs"
  - "crates/channels/src/inbound/list_router/test.rs"
  - "crates/chat/src/inbound/test.rs"
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
  - "crates/contacts/src/inbound/http/test.rs"
  - "crates/crm/src/inbound/axum_extractors/test.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/http.rs"
  - "crates/crm/src/outbound/companies_repo/test/list_company_contacts_page/http.rs"
  - "crates/crm/src/outbound/companies_repo/test/member_access.rs"
  - "crates/crm/src/outbound/companies_repo/test/previews.rs"
  - "crates/crm/tests/pipeline_workflows/http.rs"
  - "crates/crm/tests/pipelines.rs"
  - "crates/databases/src/inbound/axum_router/test/fakes.rs"
  - "crates/databases_sql/src/service/test/http.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/email/src/inbound/axum/send_router.rs"
  - "crates/email/src/inbound/axum/send_router/test.rs"
  - "crates/entity_access/src/inbound/axum_extractors/initiative/test.rs"
  - "crates/entity_access/src/inbound/axum_extractors/principal/test.rs"
  - "crates/entity_access/src/inbound/axum_extractors/test_support.rs"
  - "crates/entity_registry/entity_registry/src/domain/creation_principal/test.rs"
  - "crates/external_chat/src/inbound/router/test.rs"
  - "crates/forms/src/inbound/axum_router/test/fakes.rs"
  - "crates/macro_authorization/AGENTS.md"
  - "crates/macro_authorization/src/domain/bot_authorizer.rs"
  - "crates/macro_authorization/src/domain/harness_authorizer.rs"
  - "crates/macro_authorization/src/domain/models.rs"
  - "crates/macro_authorization/src/domain/models/test.rs"
  - "crates/macro_authorization/src/domain/service/test.rs"
  - "crates/macro_authorization/src/inbound.rs"
  - "crates/macro_authorization/src/inbound/axum.rs"
  - "crates/macro_authorization/src/inbound/axum/program.rs"
  - "crates/macro_authorization/src/inbound/axum/program/test.rs"
  - "crates/macro_authorization/src/inbound/axum/test.rs"
  - "crates/macro_authorization/src/inbound/axum/user.rs"
  - "crates/macro_authorization/src/inbound/axum/user/test.rs"
  - "crates/macro_authorization/src/lib.rs"
  - "crates/macro_authorization/src/outbound/macro_auth.rs"
  - "crates/macro_authorization/src/outbound/macro_auth/test.rs"
  - "crates/projects/src/inbound/axum_router/tests.rs"
  - "crates/properties/src/inbound/axum_router/test.rs"
  - "crates/scheduled_action/src/inbound/axum_router/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/suggestion_generation/src/inbound/router/test.rs"
  - "crates/suggestions/src/inbound/router/test.rs"
  - "crates/webhook/src/inbound/axum_router/test.rs"
  - "crates/whatsapp_linked/src/inbound/router/test/http.rs"
  - "services/agent_harness_service/src/computers/claude/test.rs"
  - "services/email_service/src/api/email/drafts/scheduled/upsert.rs"
severity: user-facing
source: enriched
---

# fix(auth): refuse routine-signed tokens on person-only routes

[#10941](https://github.com/macro-inc/macro/pull/10941), merged 2026-11-16.

## Symptom

Person-only approval and decision routes could accept a routine program credential.

## Root cause

The authorization check did not carry routine attribution through the shared authorization model.

## Fix

Propagate routine attribution and apply `is_program_run` at person-only route boundaries. Extend the existing authorization checks to routine programs.

## How it was found

_not recorded_

## Prevention

Added routine attribution and route denial coverage in `macro_authorization/src/inbound/axum/program/test.rs` and in the approval router tests.

## Prior art

None found.

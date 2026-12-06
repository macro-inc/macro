---
pr: 8286
title: "fix(code-mode): attribute SDK messages to the session agent"
date: 2026-10-19
area: "code-mode"
crates:
  - "agent_code_mode"
  - "agent_egress"
  - "agent_harness"
  - "agent_harness_service"
  - "agent_session"
  - "authentication_service"
  - "bots"
  - "channels"
  - "chat"
  - "code-mode-sdk"
  - "contacts"
  - "crm"
  - "databases"
  - "documents"
  - "entity_access"
  - "entity_registry"
  - "forms"
  - "local_e2e_test_support"
  - "macro_auth"
  - "macro_authorization"
  - "messages"
  - "projects"
  - "properties"
  - "scheduled_action"
  - "webhook"
paths:
  - "Cargo.lock"
  - "crates/agent_code_mode/AGENTS.md"
  - "crates/agent_code_mode/SKILL.md"
  - "crates/agent_code_mode/src/domain/models.rs"
  - "crates/agent_code_mode/src/domain/service.rs"
  - "crates/agent_code_mode/src/domain/service/test.rs"
  - "crates/agent_egress/AGENTS.md"
  - "crates/agent_egress/src/outbound/macro_mcp.rs"
  - "crates/agent_harness/src/inbound/runtime_gateway/test.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/agent_session/src/inbound/coding_agents/test.rs"
  - "crates/agent_session/src/inbound/routine_sessions/test.rs"
  - "crates/bots/src/inbound/axum_router/tests.rs"
  - "crates/bots/src/inbound/channel_webhook_router/tests.rs"
  - "crates/channels/src/inbound/axum_router/test.rs"
  - "crates/channels/src/inbound/list_router/test.rs"
  - "crates/chat/src/inbound/test.rs"
  - "crates/contacts/src/inbound/http/test.rs"
  - "crates/crm/src/inbound/axum_extractors/test.rs"
  - "crates/crm/tests/pipelines.rs"
  - "crates/databases/src/inbound/axum_router/test/fakes.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/entity_access/AGENTS.md"
  - "crates/entity_access/src/inbound/axum_extractors.rs"
  - "crates/entity_access/src/inbound/axum_extractors/initiative/test.rs"
  - "crates/entity_access/src/inbound/axum_extractors/principal.rs"
  - "crates/entity_access/src/inbound/axum_extractors/principal/test.rs"
  - "crates/entity_access/src/inbound/axum_extractors/test_support.rs"
  - "crates/entity_registry/entity_registry/src/domain/creation_principal/test.rs"
  - "crates/forms/src/inbound/axum_router/test/fakes.rs"
  - "crates/local_e2e_test_support/src/jwt.rs"
  - "crates/macro_auth/AGENTS.md"
  - "crates/macro_auth/Cargo.toml"
  - "crates/macro_auth/src/macro_api_token.rs"
  - "crates/macro_auth/src/middleware/decode_jwt.rs"
  - "crates/macro_auth/src/middleware/decode_jwt/agent_test.rs"
  - "crates/macro_authorization/AGENTS.md"
  - "crates/macro_authorization/src/domain/bot_authorizer.rs"
  - "crates/macro_authorization/src/domain/harness_authorizer.rs"
  - "crates/macro_authorization/src/domain/models.rs"
  - "crates/macro_authorization/src/domain/models/test.rs"
  - "crates/macro_authorization/src/domain/ports.rs"
  - "crates/macro_authorization/src/domain/service.rs"
  - "crates/macro_authorization/src/domain/service/test.rs"
  - "crates/macro_authorization/src/inbound/axum.rs"
  - "crates/macro_authorization/src/inbound/axum/test.rs"
  - "crates/macro_authorization/src/inbound/axum/user.rs"
  - "crates/macro_authorization/src/inbound/axum/user/test.rs"
  - "crates/macro_authorization/src/outbound/macro_auth.rs"
  - "crates/macro_authorization/src/outbound/macro_auth/test.rs"
  - "crates/messages/AGENTS.md"
  - "crates/messages/src/inbound/axum_router.rs"
  - "crates/projects/src/inbound/axum_router/tests.rs"
  - "crates/properties/src/inbound/axum_router/test.rs"
  - "crates/webhook/src/inbound/axum_router/test.rs"
  - "docs/agent-guide/ai-chat.md"
  - "packages/code-mode-sdk/README.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/code_mode.rs"
  - "services/agent_harness_service/src/code_mode/test.rs"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/jwt/macro_api_token.rs"
  - "services/scheduled_action/src/inbound/axum_router/test.rs"
severity: user-facing
source: enriched
---

# fix(code-mode): attribute SDK messages to the session agent

[#8286](https://github.com/macro-inc/macro/pull/8286), merged 2026-10-19.

## Symptom

Code-mode SDK posts appeared in channels under the owner's name instead of the session agent.

## Root cause

The owner credential carried the user's authority without the authenticated session agent's sender identity.

## Fix

Sign the agent identity into the code-mode credential and retain it through token exchange. Use it for new channel message attribution while preserving the owner's permissions and the requesting-user attribution.

## How it was found

_not recorded_

## Prevention

Update `crates/agent_code_mode/src/domain/service/test.rs` and the auth and posting tests for signed claims, custom agents, and denied or spoofed requests.

## Prior art

None found.

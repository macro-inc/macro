---
pr: 12585
title: "fix(macrod): keep running sessions' Macro access across reconnects"
date: 2026-12-03
area: "macrod"
crates:
  - "agent_changes"
  - "agent_egress"
  - "agent_harness"
  - "agent_harness_service"
  - "agent_inmem"
  - "agent_runtime_protocol"
  - "agent_session"
  - "agent_trigger"
  - "coding_agent_worker"
  - "harnesses"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-164b5b03699a83f409ca016228c63a5b88b43f2eae08435467a2a07159f6b229.json"
  - ".sqlx/query-2261fdb6ca515353e2da7cdb9003a315416cbee65bd884d3989fba88c0e76e77.json"
  - ".sqlx/query-4f7c39c5dd032275dd625e483e64f5db9ce533144683fa69c751fa355a5d4e4c.json"
  - ".sqlx/query-66dbe32f5b66979708056d0f85208234a02d64a4ed335dfa0f5cadf4063bb7f0.json"
  - ".sqlx/query-a6e93ac1d004cd739b0fc8ec312ec2e79d0e335927fd890766eea8fd5c6c4f78.json"
  - ".sqlx/query-ab9cffabd0956a82a2bbc55d9a0ffbf98b7b7bc9cc99a03db4e3c690b653317d.json"
  - ".sqlx/query-b5d14520a85b6d82f224d5c056d9e1dc3a056497c25495248f025f5263ceaa8e.json"
  - ".sqlx/query-e1c3642ea69ed36d50a2c129b5180de6e6f3908dcf1cd4de86eb1a50ae6a3323.json"
  - ".sqlx/query-e893cffba46dd5436ba0b958c1659aff1444cdd4edef0434eb630f6487f9cf17.json"
  - "Cargo.lock"
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-agent/component/StaleRuntimeCredentialNotice.tsx"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/local-runtime.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/agentSessionResponse.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/harnessSession.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/agent_changes/src/domain/service.rs"
  - "crates/agent_egress/Cargo.toml"
  - "crates/agent_egress/src/domain/model.rs"
  - "crates/agent_egress/src/domain/model/test.rs"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/runtime_closed.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/lifecycle.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/runtime_credential.rs"
  - "crates/agent_harness/src/outbound/cursor/manager/test.rs"
  - "crates/agent_harness/src/outbound/routing/test.rs"
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "crates/agent_inmem/src/outbound/manager/test.rs"
  - "crates/agent_runtime_protocol/AGENTS.md"
  - "crates/agent_runtime_protocol/src/domain/credential.rs"
  - "crates/agent_runtime_protocol/src/domain/credential/test.rs"
  - "crates/agent_runtime_protocol/src/domain/mod.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/activity_summary.rs"
  - "crates/agent_session/src/domain/connection.rs"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/domain/session/actors.rs"
  - "crates/agent_session/src/domain/session/session.rs"
  - "crates/agent_session/src/domain/session/types.rs"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/agent_session/src/testing.rs"
  - "crates/agent_trigger/src/domain/service/test.rs"
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/commands.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/credential.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/credential/test.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/permission/test.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/coding_agent_worker/src/tui/ui/pages/sessions.rs"
  - "crates/harnesses/src/domain/models.rs"
  - "crates/harnesses/src/outbound/pg_harness_repo.rs"
  - "crates/macro_db_client/migrations/20261202212050_agent_session_runtime_credential_stale.sql"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "packages/sdk/specs/storage.json"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/computers/wake.rs"
  - "services/agent_harness_service/src/computers/wake/test.rs"
  - "services/agent_harness_service/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(macrod): keep running sessions' Macro access across reconnects

[#12585](https://github.com/macro-inc/macro/pull/12585), merged 2026-12-03.

## Symptom

Running native sessions could lose access to MCP servers after the runtime reconnected.

## Root cause

Binding minted a new egress token and replaced the stored hash while the native process kept its launch credential.

## Fix

Ask the runtime for the running session's credential and reuse it when its hash matches. Record and display stale credential state and let the worker relaunch a stale idle session before the next prompt.

## How it was found

_not recorded_

## Prevention

Add credential protocol tests, session persistence coverage, and native credential recovery tests in `coding_agent_worker/src/herdr/acp_agent/credential/test.rs`.

## Prior art

None found.

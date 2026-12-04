---
pr: 10786
title: "fix(agents): keep agent teammates out of agent pickers"
date: 2026-11-13
area: "agents"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_session"
  - "ai_tools"
  - "authentication_service"
  - "bots"
  - "coding_agent_worker"
  - "document_storage_service"
  - "harnesses"
  - "hosted_runtimes"
  - "scheduled_action"
  - "sdk"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-86071b8b5bc762a3a2981f5a59899f29a0489c3f9a6724aa5de64d178f0e7b5d.json"
  - "Cargo.lock"
  - "apps/web/src/features/agents-view/queries/agent-roster-source.ts"
  - "apps/web/src/features/runtime-sharing/core/agent-stop.ts"
  - "apps/web/src/features/runtime-sharing/views/AgentRuntime.tsx"
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/features/settings/Harness.test.tsx"
  - "apps/web/src/features/settings/Harness.tsx"
  - "apps/web/src/features/settings/components/agent-setup-strips.tsx"
  - "apps/web/src/features/settings/components/teammate-runtimes-section.test.tsx"
  - "apps/web/src/features/settings/components/teammate-runtimes-section.tsx"
  - "apps/web/src/features/settings/computers/browser-test/stubs/harnesses.ts"
  - "apps/web/src/features/settings/computers/views/computer-buy-flow.tsx"
  - "apps/web/src/features/settings/computers/views/computer-setup-dialog.tsx"
  - "apps/web/src/lib/queries/agents/offline-runtimes.ts"
  - "apps/web/src/lib/queries/harnesses/harnesses.ts"
  - "apps/web/src/lib/queries/harnesses/runnable.test.ts"
  - "apps/web/src/lib/queries/harnesses/runnable.ts"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/harness.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/harnessTeamAgentUserId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/agent_harness/Cargo.toml"
  - "crates/agent_harness/src/domain/service/test/chat_reply/conversations.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/error.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/ports/test.rs"
  - "crates/agent_session/src/domain/routines/models.rs"
  - "crates/agent_session/src/domain/routines/service.rs"
  - "crates/agent_session/src/domain/routines/service/test.rs"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/agent_session/src/inbound/routine_sessions.rs"
  - "crates/ai_tools/Cargo.toml"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/ai_tools/src/tool_context/agent_name/test.rs"
  - "crates/bots/AGENTS.md"
  - "crates/bots/Cargo.toml"
  - "crates/bots/src/domain/ports.rs"
  - "crates/bots/src/domain/service.rs"
  - "crates/bots/src/domain/service/agent_dm.rs"
  - "crates/bots/src/domain/service/harness_agents.rs"
  - "crates/bots/src/domain/service/test.rs"
  - "crates/bots/src/inbound/axum_router.rs"
  - "crates/bots/src/inbound/axum_router/tests.rs"
  - "crates/bots/src/inbound/channel_webhook_router.rs"
  - "crates/bots/src/inbound/toolset.rs"
  - "crates/bots/src/outbound/pg_bots_repo/tests.rs"
  - "crates/coding_agent_worker/src/tui/ui/pages/config/test.rs"
  - "crates/harnesses/AGENTS.md"
  - "crates/harnesses/Cargo.toml"
  - "crates/harnesses/src/domain/models.rs"
  - "crates/harnesses/src/domain/ports.rs"
  - "crates/harnesses/src/domain/service.rs"
  - "crates/harnesses/src/domain/service/test.rs"
  - "crates/harnesses/src/inbound/axum_router/test.rs"
  - "crates/harnesses/src/outbound/pg_harness_repo.rs"
  - "crates/hosted_runtimes/AGENTS.md"
  - "crates/hosted_runtimes/src/outbound/pg.rs"
  - "crates/hosted_runtimes/src/outbound/pg/agents.rs"
  - "crates/hosted_runtimes/src/outbound/pg/test/agents.rs"
  - "crates/scheduled_action/src/inbound/axum_router.rs"
  - "docs/agent-guide/settings.md"
  - "docs/architecture/macro-computers.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "services/agent_harness_service/src/bots_directory.rs"
  - "services/agent_harness_service/src/coding_agents/test.rs"
  - "services/agent_harness_service/src/computers.rs"
  - "services/agent_harness_service/src/computers/claude/test.rs"
  - "services/agent_harness_service/src/computers/default_agent/test.rs"
  - "services/agent_harness_service/src/computers/harnessd/fakes.rs"
  - "services/agent_harness_service/src/main.rs"
  - "services/agent_harness_service/src/model_providers/access.rs"
  - "services/agent_harness_service/src/trigger.rs"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/api/context.rs"
  - "services/authentication_service/src/server.rs"
  - "services/document_storage_service/Cargo.toml"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/outbound/agent_dm_authorizer.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(agents): keep agent teammates out of agent pickers

[#10786](https://github.com/macro-inc/macro/pull/10786), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

An agent teammate (Invite → Agent) is a member people reach by DM or in
channels. Its computer enrolls a macrod harness owned by the team's owner and
admins, and that harness showed up in every runtime list: anyone could save an
agent on it or start a session there, from the Agents page, the composer,
"Where it runs", or the MCP/code-mode agent tools.

## Fix

Server:

- `hosted_runtimes`: `PgComputerAgents` is `ComputerAgents` on its own (the
  computer → agent link team_agents already reads, without
  `PgComputerRepo`'s guard pool and billing policy). It implements harnesses'
  new `ComputerTeamAgents` port.
- `harnesses`: `HarnessServiceImpl` takes that port. The usable list, the
  directory and a patch's answer carry `team_agent_user_id` on an agent
  computer's harness. It stays in `GET /harnesses`, where Bring your AI finds
  it by `computer_id`. `HarnessTeamAgents::harness_team_agent` (trusted)
  answers for one harness.
- `bots`: agent create, update and patch refuse such a harness with
  `BotError::AgentTeammateComputer`, a 409: "This computer belongs to an agent
  teammate. Message them instead." The service takes `HarnessTeamAgents` as a
  required parameter, wired at every composition root.
- `agent_session`: `BotFacts::on_team_agent_computer`, filled by
  agent_harness_service's `PgBotDirectory` through the harness service.
  `persona_for_owner` (composer create, routines, and the MCP/code-mode
  `CreateAgentSession` and dispatch tools) and a runtime's external create
  (macrod's `coding_agent_worker`) refuse it with `TeamAgentComputer` (409).

Web:

- `lib/queries/harnesses/runnable.ts`: `isTeamAgentComputer` and
  `runnableHarnesses`, behind `useRunnableHarnessesQuery` and
  `useRunnableHarnessDirectoryQuery` (a `select` over the same cache). The
  Agents roster and composer, settings Agents and Where it runs, the setup
  strips, teammates' machines, the runtime-sharing views and offline runtimes
  read them. Bring your AI and the Macro computers rows keep the full list; the
  settings runtime list already shows computers only under Macro computers.
- Computer setup offers no Try it or Create agent here on an agent computer.
- Regenerated the storage client and SDK.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/Agents.test.tsx`
- `apps/web/src/features/settings/Harness.test.tsx`
- `apps/web/src/features/settings/components/teammate-runtimes-section.test.tsx`
- `apps/web/src/features/settings/computers/browser-test/stubs/harnesses.ts`
- `apps/web/src/lib/queries/harnesses/runnable.test.ts`
- `crates/bots/src/inbound/axum_router/tests.rs`
- `crates/bots/src/outbound/pg_bots_repo/tests.rs`

## Prior art

_not recorded_

---
pr: 9759
title: "fix(bots): enable configured agents for mention dispatch"
date: 2026-11-05
area: "bots"
crates:
  - "agent_trigger"
  - "bots"
  - "docs"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-0080bc761b88fe6e5813cfcb125771835bc31ee0650c53249b97255fadc98134.json"
  - "apps/docs/AI/mcp/tools/configure-bot.mdx"
  - "apps/docs/AI/mcp/tools/create-bot.mdx"
  - "apps/web/src/features/channel/Bots/BotAgentSection.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/bot.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createBotRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createBotRequestHasAgent.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createChannelScopedBotRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createChannelScopedBotRequestHasAgent.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/patchBotRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/patchBotRequestHasAgent.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/agent_trigger/src/domain/service/test.rs"
  - "crates/agent_trigger/src/domain/service/test/configured_agent.rs"
  - "crates/bots/AGENTS.md"
  - "crates/bots/src/domain/models.rs"
  - "crates/bots/src/domain/ports.rs"
  - "crates/bots/src/inbound/toolset/configure_bot.rs"
  - "crates/bots/src/inbound/toolset/create_bot.rs"
  - "crates/bots/src/inbound/toolset/types.rs"
  - "crates/bots/src/outbound/pg_bots_repo.rs"
  - "crates/bots/src/outbound/pg_bots_repo/tests.rs"
  - "crates/bots/src/outbound/pg_bots_repo/tests/agent_enabled.rs"
  - "crates/macro_db_client/migrations/20261105072859_enable_configured_bot_agents.sql"
  - "docs/agent-guide/settings.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: backfilled
---

# fix(bots): enable configured agents for mention dispatch

[#9759](https://github.com/macro-inc/macro/pull/9759), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Saving an agent configuration (update, patch, or the ConfigureAgent tool) left
`has_agent` as it was, and mention dispatch refuses any agent with the flag
off. A configured chat agent whose flag was false therefore dropped every
mention without any signal.

MACRO-3957

## Fix

- Set `has_agent = true` in the agent update transaction, which serves both
  update and patch; agent creation already set it. Doing it in the same
  statement as the configuration write means a save can't succeed while
  leaving the flag off.
- Backfill migration: enable `has_agent` on every bot that has an agent
  configuration, whatever its harness. Plain bots keep their flag. The stored
  flag can't tell a legacy `false` from a deliberate opt-out, so the backfill
  follows the same rule as saving a configuration.
- Rename the bot setting from "Show in model selector" to "Enable AI agent", with
  copy that covers mentions and chat agents, not only external runtimes. Describe
  `has_agent` the same way in the API and tool schemas, and regenerate the
  OpenAPI clients, SDK specs and MCP tool pages.
- Tests: update and patch re-enable a disabled agent (this fails without the
  fix), the backfill is repeatable and leaves plain bots alone, and a non-coding
  agent's mention dispatches only when the flag is on.

This replaces the closed #8992, rebased onto current main.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/bots/src/outbound/pg_bots_repo/tests.rs`
- `crates/bots/src/outbound/pg_bots_repo/tests/agent_enabled.rs`

## Prior art

_not recorded_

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
source: enriched
---

# fix(bots): enable configured agents for mention dispatch

[#9759](https://github.com/macro-inc/macro/pull/9759), merged 2026-11-05.

## Symptom

Mentions of a configured agent could be silently ignored.

## Root cause

The agent configuration update did not set `has_agent`, but mention dispatch required
the flag even for a configured chat agent.

## Fix

`crates/bots/src/outbound/pg_bots_repo.rs` enables the flag in the same statement as the
configuration write.
`crates/macro_db_client/migrations/20261105072859_enable_configured_bot_agents.sql`
backfills configured agents, and the frontend and API describe the flag's mention
behavior.

## How it was found

_not recorded_

## Prevention

`crates/bots/src/outbound/pg_bots_repo/tests/agent_enabled.rs` covers updates, patches,
and repeatable backfill.
`crates/agent_trigger/src/domain/service/test/configured_agent.rs` verifies mention
dispatch for a non-coding agent.

## Prior art

- [#8992](https://github.com/macro-inc/macro/pull/8992): Earlier version of the configured-agent dispatch fix.

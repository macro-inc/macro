---
pr: 8303
title: "fix(agents): replace legacy chat tools with session workflows"
date: 2026-10-20
area: "agents"
crates:
  - "agent_code_mode"
  - "agent_inmem"
  - "agent_session"
  - "ai_tools"
  - "channels"
  - "docs"
  - "favorites"
  - "web"
paths:
  - ".github/workflows/code_check_cloud_storage.yml"
  - "Cargo.lock"
  - "apps/docs/AGENTS.md"
  - "apps/docs/AI/mcp/tools/content-search.mdx"
  - "apps/docs/AI/mcp/tools/create-agent-session.mdx"
  - "apps/docs/AI/mcp/tools/create-channel-media-upload.mdx"
  - "apps/docs/AI/mcp/tools/create-confirmed-calendar-event.mdx"
  - "apps/docs/AI/mcp/tools/create-project.mdx"
  - "apps/docs/AI/mcp/tools/create-tag.mdx"
  - "apps/docs/AI/mcp/tools/discover-connectors.mdx"
  - "apps/docs/AI/mcp/tools/display-results.mdx"
  - "apps/docs/AI/mcp/tools/duplicate-item.mdx"
  - "apps/docs/AI/mcp/tools/get-entity-properties.mdx"
  - "apps/docs/AI/mcp/tools/index.mdx"
  - "apps/docs/AI/mcp/tools/list-entities.mdx"
  - "apps/docs/AI/mcp/tools/list-notifications.mdx"
  - "apps/docs/AI/mcp/tools/load-tools.mdx"
  - "apps/docs/AI/mcp/tools/manage-agent-session.mdx"
  - "apps/docs/AI/mcp/tools/move-to-project.mdx"
  - "apps/docs/AI/mcp/tools/move-to-trash.mdx"
  - "apps/docs/AI/mcp/tools/mute-notifications.mdx"
  - "apps/docs/AI/mcp/tools/name-search.mdx"
  - "apps/docs/AI/mcp/tools/read-agent-session-sharing.mdx"
  - "apps/docs/AI/mcp/tools/read-agent-session.mdx"
  - "apps/docs/AI/mcp/tools/read-chat.mdx"
  - "apps/docs/AI/mcp/tools/read-project.mdx"
  - "apps/docs/AI/mcp/tools/read-thread.mdx"
  - "apps/docs/AI/mcp/tools/rename-item.mdx"
  - "apps/docs/AI/mcp/tools/search-tools.mdx"
  - "apps/docs/AI/mcp/tools/send-confirmed-email.mdx"
  - "apps/docs/AI/mcp/tools/send-email.mdx"
  - "apps/docs/AI/mcp/tools/set-entity-property.mdx"
  - "apps/docs/AI/mcp/tools/set-favorite.mdx"
  - "apps/docs/AI/mcp/tools/share-with-channel.mdx"
  - "apps/docs/AI/mcp/tools/update-agent-session-sharing.mdx"
  - "apps/docs/AI/mcp/tools/update-sharing.mdx"
  - "apps/docs/config/tool-pages.json"
  - "apps/docs/docs.json"
  - "apps/docs/scripts/generate-mcp-tool-pages.ts"
  - "apps/web/src/features/block-agent/component/parts/MacroToolCall.tsx"
  - "apps/web/src/features/block-agent/state/tool-approval-wording.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/AgentSessionActions.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/AgentSessionActions.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/LegacyConversationTools.test.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/ListEntities.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/ReadAgentSession.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/ReadAgentSession.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/handler.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/tool.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/AGENTS.md"
  - "crates/agent_code_mode/SKILL.md"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/agent_code_mode/src/domain/service.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/outbound/rig_engine/test.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/Cargo.toml"
  - "crates/agent_session/src/domain/coding_agents.rs"
  - "crates/agent_session/src/domain/coding_agents/test.rs"
  - "crates/agent_session/src/domain/mod.rs"
  - "crates/agent_session/src/domain/read.rs"
  - "crates/agent_session/src/domain/read/test.rs"
  - "crates/agent_session/src/domain/tool_actions.rs"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/agent_session/src/inbound/axum_router/test/tool_actions.rs"
  - "crates/agent_session/src/inbound/axum_router/tool_actions.rs"
  - "crates/agent_session/src/inbound/coding_agents.rs"
  - "crates/agent_session/src/inbound/coding_agents/test.rs"
  - "crates/agent_session/src/inbound/toolset/coding_agents.rs"
  - "crates/agent_session/src/inbound/toolset/coding_agents/test.rs"
  - "crates/agent_session/src/inbound/toolset/manage_agent_session.rs"
  - "crates/agent_session/src/inbound/toolset/mod.rs"
  - "crates/agent_session/src/inbound/toolset/read_agent_session.rs"
  - "crates/agent_session/src/inbound/toolset/read_agent_session/test.rs"
  - "crates/agent_session/src/inbound/toolset/sharing.rs"
  - "crates/agent_session/src/outbound/coding_agents_client.rs"
  - "crates/agent_session/src/outbound/coding_agents_client/test.rs"
  - "crates/agent_session/src/outbound/mod.rs"
  - "crates/agent_session/src/outbound/session_actions_client.rs"
  - "crates/ai_tools/AGENTS.md"
  - "crates/ai_tools/Cargo.toml"
  - "crates/ai_tools/src/bin/gen_tool_schemas.rs"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/ai_tools/src/frontend_compat.rs"
  - "crates/ai_tools/src/lib.rs"
  - "crates/ai_tools/src/search/search_service/content.rs"
  - "crates/ai_tools/src/search/search_service/name.rs"
  - "crates/ai_tools/src/search/search_service/types.rs"
  - "crates/ai_tools/src/search/search_service/types/test.rs"
  - "crates/ai_tools/src/self_knowledge.rs"
  - "crates/ai_tools/src/test.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/ai_tools/src/tool_context/agent_sessions.rs"
  - "crates/ai_tools/src/tool_context/coding_agents.rs"
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/inbound/toolset/share_with_channel.rs"
  - "crates/favorites/AGENTS.md"
paths_total: 143
severity: user-facing
source: enriched
---

# fix(agents): replace legacy chat tools with session workflows

[#8303](https://github.com/macro-inc/macro/pull/8303), merged 2026-10-20.

## Symptom

An agent could discover legacy chat operations but could not read an agent-session
mention to investigate its run.

## Root cause

The shared executable toolsets and generic entity operations still targeted legacy chat
entities after the app moved conversations to agent sessions.

## Fix

`crates/agent_session/src/inbound/toolset/` adds session reads, lifecycle, and sharing
tools through existing access policy. `crates/ai_tools/` and the host registries expose
sessions in search and discovery and retire executable chat tools. MCP docs come from
the active registry, while old schemas remain available to frontend transcript parsing.

## How it was found

_not recorded_

## Prevention

`crates/agent_session/src/inbound/toolset/read_agent_session/test.rs` and
`coding_agents/test.rs` cover session tools.
`services/mcp_service/src/tool_service/test.rs` and
`packages/code-mode-sdk/src/documentation.test.ts` cover discovery and documentation,
and the frontend tool tests exercise new and historical cards.

## Prior art

- [#5710](https://github.com/macro-inc/macro/pull/5710): Repairs the MCP tool documentation generator used by the registry.

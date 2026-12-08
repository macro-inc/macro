---
pr: 13295
title: "fix(teammate-sidebar): portrait editor, live names and tasks from QA"
date: 2026-12-03
area: "teammate-sidebar"
crates:
  - "authentication_service"
  - "sdk"
  - "team_agents"
  - "web"
paths:
  - ".sqlx/query-402593a20943c839e3bff39237b9de27739a02a54c4a09af9c8a1e2217097897.json"
  - ".sqlx/query-80b14458ba8538bcf1f01b30be629cd972dfd12964c45b2d5c563fe659cff419.json"
  - ".sqlx/query-ec81c77c8cdb0f6cc61cea79704235f7453fb4b3cf2179c92b73961a75b67ab9.json"
  - "apps/web/src/features/agent-creator/components/portrait-picker.tsx"
  - "apps/web/src/features/agent-creator/primitives/create-agent-creator.test.ts"
  - "apps/web/src/features/agent-creator/primitives/create-agent-creator.ts"
  - "apps/web/src/features/agents-view/core/teammate-agents.test.ts"
  - "apps/web/src/features/agents-view/core/teammate-agents.ts"
  - "apps/web/src/features/agents-view/views/agents-sidebar/teammate-agents-section.tsx"
  - "apps/web/src/features/block-channel/component/Top.tsx"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/teammate-sidebar/AGENTS.md"
  - "apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts"
  - "apps/web/src/features/teammate-sidebar/browser-test/sidebar.tsx"
  - "apps/web/src/features/teammate-sidebar/browser-test/stubs/channels.ts"
  - "apps/web/src/features/teammate-sidebar/browser-test/stubs/use-tasks-query.ts"
  - "apps/web/src/features/teammate-sidebar/primitives/conversation-name.ts"
  - "apps/web/src/features/teammate-sidebar/primitives/teammate-edits.ts"
  - "apps/web/src/features/teammate-sidebar/views/panes/tasks-pane.tsx"
  - "apps/web/src/features/teammate-sidebar/views/shared/teammate-face-dialog.tsx"
  - "apps/web/src/features/teammate-sidebar/views/shared/teammate-sidebar-body.tsx"
  - "apps/web/src/features/teammate-sidebar/views/teammate-header-face.tsx"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/agentPortrait.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/createTeamAgent.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/createTeamAgentPortrait.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/portraitBackground.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/portraitColour.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/teamAgent.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/teamAgentPortrait.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/updateTeamAgent.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/updateTeamAgentPortrait.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/team_agents/AGENTS.md"
  - "crates/team_agents/src/domain/browser_proxies/test.rs"
  - "crates/team_agents/src/domain/models.rs"
  - "crates/team_agents/src/domain/oversight/test.rs"
  - "crates/team_agents/src/domain/service.rs"
  - "crates/team_agents/src/domain/service/profile.rs"
  - "crates/team_agents/src/domain/service/test.rs"
  - "crates/team_agents/src/domain/service/test/profile.rs"
  - "crates/team_agents/src/inbound/axum_router.rs"
  - "crates/team_agents/src/inbound/axum_router/test.rs"
  - "crates/team_agents/src/outbound/agent_git_repos/test.rs"
  - "crates/team_agents/src/outbound/pg_team_agents_repo.rs"
  - "crates/team_agents/src/outbound/pg_team_agents_repo/test.rs"
  - "crates/team_agents/src/outbound/setup_notices/test.rs"
  - "docs/agent-guide/settings.md"
  - "packages/sdk/generated/auth/index.ts"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/authentication_service/src/api/swagger.rs"
severity: user-facing
source: enriched
---

# fix(teammate-sidebar): portrait editor, live names and tasks from QA

[#13295](https://github.com/macro-inc/macro/pull/13295), merged 2026-12-03.

## Symptom

Agent portrait editing could reset the existing look, and a renamed teammate could keep the old name in the conversation UI. The open Tasks pane could miss newly created tasks.

## Root cause

Portrait configuration was not persisted alongside the picture. Conversation labels did not respond to changes in the teammate cache, and the Tasks pane lacked a refresh for new work.

## Fix

Persist the portrait in `persona_seed.portrait` and initialize the editor from it. Use the teammate cache for conversation names and refresh Tasks on a status change or while the pane stays open. Adjust the setup avatar and mobile swatch layout.

## How it was found

QA reproduced the problems on a local stack.

## Prevention

Add portrait repository, service, and router cases and teammate sidebar browser coverage.

## Prior art

None found.

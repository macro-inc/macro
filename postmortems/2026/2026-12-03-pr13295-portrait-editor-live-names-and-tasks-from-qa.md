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
source: backfilled
---

# fix(teammate-sidebar): portrait editor, live names and tasks from QA

[#13295](https://github.com/macro-inc/macro/pull/13295), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

QA of the agent teammates on a local stack found these side-panel problems:
- The picture editor opened on a default look, not the agent's portrait. Saving after one change wiped the rest.
- After a rename, the DM header, split title and composer placeholder kept the old name until a reload.
- During setup, the Agents row greyed out a face that the panel showed in colour.
- On phone, the picture sheet's pencil button covered the Blue and Teal swatches.
- The Tasks pane missed a task the teammate created while the pane was open.

## Fix

**Backend (`team_agents`)**
- An agent's portrait look (colour and background) is now stored in `persona_seed.portrait` and returned as `TeamAgent.portrait`. No migration is needed.
- Invite saves it.
- `PATCH` accepts `portrait` only together with `avatarUrl`:
  - A drawn picture stores its look.
  - An uploaded picture clears the look.
  - A rename keeps the look.
  - `portrait` without `avatarUrl` is refused with a 400.
- Regenerated the web and SDK clients.

**Web**
- The creator sends the look with the picture.
- The editor opens on the stored look. A picture with no stored look stays until something is picked, and Save with nothing changed writes nothing.
- `useConversationName`: in a teammate DM, the header, split title and composer placeholder read the teammate's name from the team's agents cache. A rename updates that cache.
- Agents rows dim a face only while the teammate is offline or has no computer.
- On touch, the picker's colours start below the pencil.
- The Tasks pane reads its list again when the teammate's status changes, and every minute while it is shown. Nothing pushes new tasks from other users.

**Tests**
- Postgres repo, service and router tests for the portrait.
- Creator tests for the look sent at Add.
- Browser tests:
  - the editor opens on the stored look (amber over dunes);
  - Save with no change sends nothing;
  - the DM title follows a rename;
  - on phone, the colours don't sit under the pencil;
  - Tasks re-reads its list on a status change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-creator/primitives/create-agent-creator.test.ts`
- `apps/web/src/features/agents-view/core/teammate-agents.test.ts`
- `apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts`
- `apps/web/src/features/teammate-sidebar/browser-test/sidebar.tsx`
- `apps/web/src/features/teammate-sidebar/browser-test/stubs/channels.ts`
- `apps/web/src/features/teammate-sidebar/browser-test/stubs/use-tasks-query.ts`

## Prior art

_not recorded_

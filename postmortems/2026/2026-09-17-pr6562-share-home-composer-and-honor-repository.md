---
pr: 6562
title: "fix(agents): share Home composer and honor repository selections"
date: 2026-09-17
area: "agents"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_inmem"
  - "agent_session"
  - "agent_trigger"
  - "coding_agent_worker"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-205a1accf8b5e0a08a8e46c7eb2911cdbd3ccc849309f9c2db63b6e6502d3dba.json"
  - ".sqlx/query-23628bbbc5c35de5511a1473dceaa2f6f3ac861a56a9292f8b728ea544d46a2a.json"
  - ".sqlx/query-25a11c79c03cc2c700b6ffbeb460daa7ce462e3b28cd04e0ab90018239051df4.json"
  - ".sqlx/query-97ef237eb6866b33fe847279d4751ade9631b5b1c1e87a059dccbe72cdc57132.json"
  - ".sqlx/query-9c81dc959ddc96e6d9bcd928bb4827184e90f2ece1838299f3d67dda72485836.json"
  - ".sqlx/query-b16931ecba057b16bf4028b613bf9f85761fe643ceb64b3185db814f1ea1a5d7.json"
  - ".sqlx/query-dacaf399371a115436903c7a02db483923b64b662f6d6671f8775ee737aca657.json"
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/components/Topbar.test.tsx"
  - "apps/web/src/features/agents-view/components/Topbar.tsx"
  - "apps/web/src/features/agents-view/core/repository.ts"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/agents-view/views/RepositoryPicker.tsx"
  - "apps/web/src/features/block-agent/component/AgentSplitHeader.tsx"
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.test.ts"
  - "apps/web/src/features/home/components/home-start-layout.tsx"
  - "apps/web/src/features/home/home-agent-composer.test.tsx"
  - "apps/web/src/features/home/home-agent-composer.tsx"
  - "apps/web/src/features/home/home-chat-input.test.tsx"
  - "apps/web/src/features/home/home-chat-input.tsx"
  - "apps/web/src/features/home/home.tsx"
  - "apps/web/src/features/home/queries/home-agent-prompt.test.ts"
  - "apps/web/src/features/home/queries/home-agent-prompt.ts"
  - "apps/web/src/features/inbox-view/components/HomeChatStart.tsx"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/createAgentSessionRequest.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/createAgentSessionRequestRepoBranch.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/createAgentSessionRequestRepoUrl.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/agent_harness/src/domain/claude/test.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/ports/test.rs"
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/open.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/reopen.rs"
  - "crates/agent_harness/src/outbound/cursor/manager.rs"
  - "crates/agent_harness/src/outbound/cursor/manager/test.rs"
  - "crates/agent_harness/src/outbound/cursor/repository_chooser.rs"
  - "crates/agent_harness/src/outbound/cursor/repository_chooser/test.rs"
  - "crates/agent_harness/src/outbound/github_repositories.rs"
  - "crates/agent_harness/src/outbound/routing/test.rs"
  - "crates/agent_inmem/src/outbound/manager/test.rs"
  - "crates/agent_session/src/bin/seed_jsonl.rs"
  - "crates/agent_session/src/domain/error.rs"
  - "crates/agent_session/src/domain/mod.rs"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/repository_branch.rs"
  - "crates/agent_session/src/domain/repository_branch/test.rs"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/agent_session/src/inbound/axum_router/test/read.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/agent_session/src/testing.rs"
  - "crates/agent_trigger/src/domain/service/test.rs"
  - "crates/coding_agent_worker/src/dispatch.rs"
  - "crates/macro_db_client/migrations/20260917192903_agent_session_repo_branch.sql"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(agents): share Home composer and honor repository selections

[#6562](https://github.com/macro-inc/macro/pull/6562), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Use the shared composer on Home under the existing Agent V3 flag, honor selected Cursor repositories and branches, and standardize the session actions menu.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/Topbar.test.tsx`
- `apps/web/src/features/agents-view/views/NewChatPage.test.tsx`
- `apps/web/src/features/block-agent/context/resolve-session-id.test.ts`
- `apps/web/src/features/home/home-agent-composer.test.tsx`
- `apps/web/src/features/home/home-chat-input.test.tsx`
- `apps/web/src/features/home/queries/home-agent-prompt.test.ts`

## Prior art

_not recorded_

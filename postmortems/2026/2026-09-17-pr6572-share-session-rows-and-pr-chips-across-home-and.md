---
pr: 6572
title: "fix(agents): share session rows and PR chips across Home and sidebar"
date: 2026-09-17
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
  - "apps/web/src/features/agents-view/core/roster.test.ts"
  - "apps/web/src/features/agents-view/core/roster.ts"
  - "apps/web/src/features/agents-view/queries/composer-models.test.ts"
  - "apps/web/src/features/agents-view/queries/composer-models.ts"
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
  - "apps/web/src/features/agents-view/views/AgentSessionListItem.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/block-agent/component/AgentPullRequestChip.tsx"
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-agent/context/AgentSessionContext.tsx"
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.test.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.ts"
  - "apps/web/src/features/inbox-view/components/HomeListEntity.tsx"
  - "apps/web/src/features/inbox-view/components/home-press.test.tsx"
  - "apps/web/src/lib/service-clients/service-agent-harness/client.test.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/client.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): share session rows and PR chips across Home and sidebar

[#6572](https://github.com/macro-inc/macro/pull/6572), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Share agent rows between Home and the Agents sidebar with linked PR status chips and the coding icon.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx`
- `apps/web/src/features/agents-view/core/roster.test.ts`
- `apps/web/src/features/agents-view/queries/composer-models.test.ts`
- `apps/web/src/features/agents-view/views/NewChatPage.test.tsx`
- `apps/web/src/features/block-agent/context/resolve-session-id.test.ts`
- `apps/web/src/features/inbox-view/components/home-press.test.tsx`
- `apps/web/src/lib/service-clients/service-agent-harness/client.test.ts`

## Prior art

_not recorded_

---
pr: 6641
title: "fix(agents): open sidebar PR link as the GitHub entity"
date: 2026-09-19
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx"
  - "apps/web/src/features/agents-view/views/AgentSessionListItem.tsx"
  - "apps/web/src/features/block-agent/component/AgentPullRequestChip.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentPullRequestChip.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): open sidebar PR link as the GitHub entity

[#6641](https://github.com/macro-inc/macro/pull/6641), merged 2026-09-19.

## Symptom

The pull request link on an Agents or Home session row always opened an external tab, even after the pull request had synced.

## Root cause

`AgentSessionListItem.tsx` rendered a direct external anchor and bypassed the entity lookup used by the session header chip.

## Fix

The session row uses `AgentPullRequestLink` from `AgentPullRequestChip.tsx`. The shared link opens the synced entity in a split and falls back to the external URL until the entity is available.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-agent/component/AgentPullRequestChip.test.tsx` checks opening the synced entity, and `apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx` updates the row fixture.

## Prior art

- [#6572](https://github.com/macro-inc/macro/pull/6572): Earlier consolidation of session rows and pull request chips.

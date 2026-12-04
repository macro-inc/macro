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
source: backfilled
---

# fix(agents): open sidebar PR link as the GitHub entity

[#6641](https://github.com/macro-inc/macro/pull/6641), merged 2026-09-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Agents/Home session row used to send **View PR #N in GitHub** to github.com. Clicking it now opens the synced GitHub PR foreign entity in a split, the same destination as the session header chip and the Magic Chip. Until the webhook mapping exists, it still falls back to GitHub and still does not open the session.

[Sidebar PR link opens the in-app GitHub entity](https://cursor.com/agents/bc-f589d506-052e-4948-ab8d-f19a5538aaa2/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fsidebar_pr_opens_in_app_split.webp)
[sidebar-pr-opens-foreign-entity.mp4](https://cursor.com/agents/bc-f589d506-052e-4948-ab8d-f19a5538aaa2/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fsidebar-pr-opens-foreign-entity.mp4)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-f589d506-052e-4948-ab8d-f19a5538aaa2?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-f589d506-052e-4948-ab8d-f19a5538aaa2&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx`
- `apps/web/src/features/block-agent/component/AgentPullRequestChip.test.tsx`

## Prior art

_not recorded_

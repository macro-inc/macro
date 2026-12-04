---
pr: 7045
title: "fix: match agent composer bottom margins to the channel input"
date: 2026-09-26
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/agents-view.css"
  - "apps/web/src/features/block-agent/component/Block.tsx"
severity: user-facing
source: backfilled
---

# fix: match agent composer bottom margins to the channel input

[#7045](https://github.com/macro-inc/macro/pull/7045), merged 2026-09-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On desktop, agent session composers sat higher above the pane bottom than the channel input. `ChannelInputContainer` uses `pb-2.5` (10px); the two agent surfaces used larger values. Both are aligned to 10px.

## How it was found

_not recorded_

## Prevention

- `just check` passes (biome, oxlint, ast-grep).
- Measured in headless Chrome (1440x900) against the local stack: the composer's rounded box bottom is at 890px in the channel view, the agent block view, and the Agents view pane — a 10px gap in all three (previously 18px and 16px respectively).

Agent block (left) vs channel (right):

[Bottom of agent block (left) and channel (right) composers after the fix](https://cursor.com/agents/bc-e6545f04-f3d6-474f-8a97-b165021ab85f/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcomposer-bottom-margins-after.png)

Agents view pane (left) vs channel (right):

[Bottom of agents view pane (left) and channel (right) composers after the fix](https://cursor.com/agents/bc-e6545f04-f3d6-474f-8a97-b165021ab85f/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fagents-view-vs-channel-after.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-e6545f04-f3d6-474f-8a97-b165021ab85f?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-e6545f04-f3d6-474f-8a97-b165021ab85f&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

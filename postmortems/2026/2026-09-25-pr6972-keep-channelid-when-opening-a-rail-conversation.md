---
pr: 6972
title: "fix(channels): keep channelId when opening a rail conversation"
date: 2026-09-25
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/channel/notification-selection.test.ts"
  - "apps/web/src/lib/queries/channel/notification-selection.ts"
severity: user-facing
source: backfilled
---

# fix(channels): keep channelId when opening a rail conversation

[#6972](https://github.com/macro-inc/macro/pull/6972), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking a channel in the Chat rail after #6947 could throw `Missing split route parameter "channelId"` (surfaced as “Failed to open conversation”). The rail was spreading the live channel entity into the preview selection and stamping a `ChannelClickTarget` (with `kind`) onto `target`. After notification hydration awaits, that selection could navigate with an undefined `channelId`.

## How it was found

_not recorded_

## Prevention

- [x] `bun run test -- src/features/next-soup/utils.test.ts src/lib/queries/channel/notification-selection.test.ts` (73 passed)
- [x] `just check`
- [x] Browser: rail-click `engineers` and Macro Support — no `Failed to open conversation` / `Missing split route parameter "channelId"`

[channel_rail_clicks_open_without_error.mp4](https://cursor.com/agents/bc-68315aa4-9e8e-485a-a849-6d84da8b2e7c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fchannel_rail_clicks_open_without_error.mp4)

[Engineers opened via rail click](https://cursor.com/agents/bc-68315aa4-9e8e-485a-a849-6d84da8b2e7c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fengineers_opened_via_rail_click.webp)
[Console search: no Failed to open conversation](https://cursor.com/agents/bc-68315aa4-9e8e-485a-a849-6d84da8b2e7c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fconsole_no_failed_to_open.webp)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-68315aa4-9e8e-485a-a849-6d84da8b2e7c?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-68315aa4-9e8e-485a-a849-6d84da8b2e7c&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

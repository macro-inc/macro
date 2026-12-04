---
pr: 8866
title: "fix(channels): expose open in new split in channel menus"
date: 2026-10-26
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/channel-actions.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): expose open in new split in channel menus

[#8866](https://github.com/macro-inc/macro/pull/8866), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

The Chat rail's channel context menu omitted **Open in new split**, leaving split navigation difficult to discover.

## Fix

- Enable the existing shared action for channel, DM, and favorite menus, including the channel title menu. Keep the existing mobile and capacity guards and the behavior that focuses conversations already open.
- Update the channel guide and frontend guidance.

Screenshots (Tailscale required): [desktop menu](http://gab-dev.tail90e751.ts.net:8721/menu.png) · [phone action drawer](http://gab-dev.tail90e751.ts.net:8721/mobile.png).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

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
source: enriched
---

# fix(channels): expose open in new split in channel menus

[#8866](https://github.com/macro-inc/macro/pull/8866), merged 2026-10-26.

## Symptom

Channel, DM and favorite menus in the Chat rail omitted Open in new split.

## Root cause

The shared `CHANNEL_ACTION_VIEW_CONTEXT` in `channel-actions.ts` set `supportsOpenInNewSplit` to false.

## Fix

Enable the existing action for rail and title menus. Continue using the shared mobile, capacity and already-open handling.

## How it was found

_not recorded_

## Prevention

Document channel split action behavior in `docs/agent-guide/channels.md`.

## Prior art

None found.

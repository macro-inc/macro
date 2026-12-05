---
pr: 8908
title: "fix(channels): restore the Macro loading indicator"
date: 2026-10-27
area: "channels"
crates:
  - "web"
paths:
  - ".agents/rules/web/ui.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/ChannelLoading.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): restore the Macro loading indicator

[#8908](https://github.com/macro-inc/macro/pull/8908), merged 2026-10-27.

## Symptom

Channel loading displayed message-shaped skeletons in the middle of the viewport even when messages would appear elsewhere.

## Root cause

In `ChannelLoading.tsx`, the loading fallback rendered simulated message geometry before the final positions were known.

## Fix

Use the shared loading animation for channel fallback states. Keep the loading status and target positioning behavior.

## How it was found

_not recorded_

## Prevention

Record the skeleton geometry and loading spinner convention in `.agents/rules/web/ui.md`.

## Prior art

None found.

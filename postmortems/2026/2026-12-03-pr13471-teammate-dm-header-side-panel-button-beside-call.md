---
pr: 13471
title: "fix(channel): teammate DM header: side panel button beside Call, status line after the tabs"
date: 2026-12-03
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-screen/browser-test/dm-header.tsx"
  - "apps/web/src/features/agent-screen/browser-test/viewer.browser.e2e.ts"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/settings/views/team-agent-dm-status.tsx"
  - "docs/agent-guide/agent-screen.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channel): teammate DM header: side panel button beside Call, status line after the tabs

[#13471](https://github.com/macro-inc/macro/pull/13471), merged 2026-12-03.

## Symptom

An agent DM's side panel toggle appeared inside the Call group. Its fixed-width status chip could abruptly collapse to a dot in narrow headers.

## Root cause

`ChannelDetail.tsx` placed status among the actions and grouped the toggle with Call. The status renderer reserved a fixed label width.

## Fix

`ChannelDetail.tsx` and `NewChannelBlockAdapter.tsx` move the side panel toggle into its own group beside Call. The status sits after the view tabs and truncates as space runs out, with the full text available in its tooltip.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agent-screen/browser-test/viewer.browser.e2e.ts` covers the DM header using the updated `dm-header.tsx` fixture.

## Prior art

None found.

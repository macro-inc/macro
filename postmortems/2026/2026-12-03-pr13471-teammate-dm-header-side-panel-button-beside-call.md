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
source: backfilled
---

# fix(channel): teammate DM header: side panel button beside Call, status line after the tabs

[#13471](https://github.com/macro-inc/macro/pull/13471), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

In a teammate DM's header the side panel toggle sat inside the Call button group, and the agent's status line sat on the right among the actions, as a fixed-width chip that jumped to a dot when space ran short.

## Fix

- The side panel toggle is its own header button (a one-button group, framed like Call) to the right of Call: desktop, touch (its own island after Call) and the channel split.
- The status line follows the Messages / Attachments / Calls tabs on the left and gives up width with an ellipsis as the header narrows, before the title or the tabs (a high flex-shrink); its full text is the tooltip. The not-running state chips (Offline, Setting up) keep dropping to a dot.
- The DM header fixture (`features/agent-screen/browser-test/dm-header`) gains `?teammate` (the teammate sidebar's state, so the toggle shows); its tests check the status line sits right after the tabs, truncates before the name, and the toggle is right of Call outside Call's group, on desktop and phone.

Docs: `docs/agent-guide/channels.md`, `docs/agent-guide/agent-screen.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-screen/browser-test/dm-header.tsx`
- `apps/web/src/features/agent-screen/browser-test/viewer.browser.e2e.ts`

## Prior art

_not recorded_

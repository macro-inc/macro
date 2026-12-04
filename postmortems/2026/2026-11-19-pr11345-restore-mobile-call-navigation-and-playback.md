---
pr: 11345
title: "fix(calls): restore mobile call navigation and playback controls"
date: 2026-11-19
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/Call/CallControls/CallControlBar.tsx"
  - "apps/web/src/features/channel/Call/CallControls/CallMediaControls.tsx"
  - "apps/web/src/features/channel/Call/open-channel-call-tab.ts"
  - "apps/web/src/features/channel/Call/primitives/use-active-call-companion.ts"
  - "apps/web/src/features/channel/Call/tests/open-channel-call-tab.test.ts"
  - "apps/web/src/features/channel/Call/views/CallParticipantTiles.tsx"
  - "apps/web/src/features/channel/Call/views/CallParticipantVolume.tsx"
  - "apps/web/src/features/channel/Call/views/MobileCallIsland.tsx"
  - "apps/web/src/features/channel/Channel/ActiveCallMessage.tsx"
  - "apps/web/src/features/channel/Channel/use-channel-tab-items.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
  - "apps/web/src/lib/i18n/locales/en/calls.ts"
  - "docs/agent-guide/calls.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(calls): restore mobile call navigation and playback controls

[#11345](https://github.com/macro-inc/macro/pull/11345), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Phone calls duplicated the live Call icon, showed the floating player over its own channel, and hid supported playback settings. Returning to a native call could leave its call drawer minimized. The translucent composer banner let scrolling messages show through.

## Fix

- Keep one channel-aware waveform in the channel view drawer.
- Show the joined-call banner above the phone composer and hide the floating player on its foreground channel.
- Back the composer's call banner with the opaque app `surface` token while retaining its tint, rounded corners, and existing 8px composer gap.
- Expand the native call drawer when returning; preserve web call-tab navigation without rejoining. Add native and web navigation regression coverage.
- Align the floating player's return action with its inner padding.
- Preserve channel images and icons in the phone list, retaining the trailing live-call badge.
- Expose phone audio settings and supported per-person playback volume through shared controls, with system-output guidance when routing is unavailable.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/open-channel-call-tab.test.ts`

## Prior art

_not recorded_

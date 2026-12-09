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
source: enriched
---

# fix(calls): restore mobile call navigation and playback controls

[#11345](https://github.com/macro-inc/macro/pull/11345), merged 2026-11-19.

## Symptom

Mobile calls could show duplicate Call icons, a floating player over the active channel, or a minimized native drawer when returning to the call.

## Root cause

Channel and floating controls did not consistently use the active call and channel state, and the control menu hid supported settings on mobile.

## Fix

The channel view uses a single call indicator and joined-call banner, and hides the floating player on its own channel. Native return expands the drawer, and mobile call controls expose supported playback settings.

## How it was found

_not recorded_

## Prevention

`channel/Call/tests/open-channel-call-tab.test.ts` covers native and web return navigation.

## Prior art

None found.

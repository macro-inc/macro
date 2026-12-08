---
pr: 7383
title: "fix(web): drop the composer microphone on touch devices"
date: 2026-10-28
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/CollapsedInput.tsx"
  - "apps/web/src/components/ui/components/SendButton.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
  - "apps/web/src/features/dictation/availability.ts"
  - "apps/web/src/features/dictation/components/dictation-controls.test.tsx"
  - "apps/web/src/features/dictation/components/dictation-controls.tsx"
  - "apps/web/src/features/dictation/components/volume-timeline.tsx"
  - "apps/web/src/features/dictation/composer-dictation.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(web): drop the composer microphone on touch devices

[#7383](https://github.com/macro-inc/macro/pull/7383), merged 2026-10-28.

## Symptom

Touch users could accidentally tap the composer dictation button next to Send.

## Root cause

The composer rendered touch-specific microphone controls alongside the send action.

## Fix

Gate dictation creation and visibility on a non-touch device and the existing flag. Remove the touch placements in channel and AI composers and the unused trailing action from `CollapsedInput.tsx`.

## How it was found

_not recorded_

## Prevention

Update touch and desktop control coverage in `features/channel/Input/tests/input-slots.test.tsx` and `features/dictation/components/dictation-controls.test.tsx`.

## Prior art

- [#6881](https://github.com/macro-inc/macro/pull/6881): Earlier change to the microphone placement and touch dictation panel.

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
source: backfilled
---

# fix(web): drop the composer microphone on touch devices

[#7383](https://github.com/macro-inc/macro/pull/7383), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The dictation microphone beside Send is easy to tap accidentally on touch
devices. Their keyboards already provide dictation.

## Fix

- Gate composer dictation on the existing rollout flag and a non-touch
  device, hiding the microphone and disabling recorder creation on touch.
- Remove the touch-only microphone placements and the unused collapsed
  input trailing action while preserving the current composer menus.
- Preserve desktop recording, confirmation, cancellation, and transcription.
- Update the channel and AI chat interaction guides.

Mobile composer comparisons: [expanded](https://cursor.com/agents/bc-1fcc7623-8cdd-4185-b106-0123299fa991/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmobile-composer-before-after.png),
[collapsed](https://cursor.com/agents/bc-1fcc7623-8cdd-4185-b106-0123299fa991/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmobile-collapsed-before-after.png).
Desktop: [composer](https://cursor.com/agents/bc-1fcc7623-8cdd-4185-b106-0123299fa991/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdesktop-composer-unchanged.png),
[recording controls](https://cursor.com/agents/bc-1fcc7623-8cdd-4185-b106-0123299fa991/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdesktop-dictation-panel.png).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/tests/input-slots.test.tsx`
- `apps/web/src/features/dictation/components/dictation-controls.test.tsx`

## Prior art

_not recorded_

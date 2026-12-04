---
pr: 8674
title: "fix(calls): open call settings from split buttons on click"
date: 2026-10-24
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallControls/CallControlBar.tsx"
  - "apps/web/src/features/channel/Call/CallControls/CallMediaControls.tsx"
  - "apps/web/src/features/channel/Call/CallOverlay.tsx"
  - "apps/web/src/features/channel/Call/tests/call-controls.test.tsx"
  - "apps/web/src/lib/core/component/media/media-device-picker.tsx"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: backfilled
---

# fix(calls): open call settings from split buttons on click

[#8674](https://github.com/macro-inc/macro/pull/8674), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

In-call settings opened on hover after a dwell delay and only stayed open once you clicked the caret to pin them. They were hard to aim at, popped open while the pointer passed over the bar, and fought with normal pointer movement. Background effects had their own toggle and hover panel, separate from the camera.

## Fix

The microphone and camera are now standard split buttons: a `ButtonGroup` holding the toggle, a `ButtonGroup.Divider`, and a `Dropdown.Trigger` caret (the same pattern as `routine-run-button.tsx`). Menus open only on click and close on Escape or an outside click. Focus returns to the caret.

```
[ 🎤 | ^ ]  [ 📷 | ^ ]  [ share ]  [ leave ]
   |    └─ Audio settings: Microphone · Speaker · Noise suppression
   └─ toggle (aria-pressed while on)
              └─ Video settings: Camera · Background tiles (None, Light, Strong, Upload)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/call-controls.test.tsx`

## Prior art

_not recorded_

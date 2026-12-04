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
source: enriched
---

# fix(calls): open call settings from split buttons on click

[#8674](https://github.com/macro-inc/macro/pull/8674), merged 2026-10-24.

## Symptom

In-call device settings opened when the pointer passed over the controls and were hard to keep open without pinning the caret.

## Root cause

`CallControlBar.tsx` used hover intent and pinning for device settings. Background effects used a separate toggle and hover panel.

## Fix

`MediaSplitButton` uses a click-triggered dropdown alongside the microphone or camera toggle. `CallMediaControls.tsx` groups audio settings under the microphone and background choices under the camera. Escape or an outside click dismisses the menu.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Call/tests/call-controls.test.tsx` updates media control interaction coverage.

## Prior art

- [#7746](https://github.com/macro-inc/macro/pull/7746): Earlier layout change that paired the call buttons and carets.

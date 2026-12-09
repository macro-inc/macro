---
pr: 10215
title: "fix(calls): keep call audio out of shared system audio"
date: 2026-11-10
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallContext.tsx"
severity: user-facing
source: enriched
---

# fix(calls): keep call audio out of shared system audio

[#10215](https://github.com/macro-inc/macro/pull/10215), merged 2026-11-10.

## Symptom

Screen sharing with system audio could echo the call back to its participants.

## Root cause

`screenShareCaptureOptions` did not ask the browser to exclude playback from the calling page.

## Fix

`apps/web/src/features/channel/Call/CallContext.tsx` adds `restrictOwnAudio: true` to screen audio capture. Supporting browsers can exclude the page's own call audio.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 12164
title: "fix(calls): stop call sounds from pausing other apps' music on iPhone"
date: 2026-11-25
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/notification-sounds/primitives/sound-player.test.ts"
  - "apps/web/src/features/notification-sounds/primitives/sound-player.ts"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: enriched
---

# fix(calls): stop call sounds from pausing other apps' music on iPhone

[#12164](https://github.com/macro-inc/macro/pull/12164), merged 2026-11-25.

## Symptom

Touching the iPhone app could pause music or podcasts playing in another app.

## Root cause

The call sound player started a media element to unlock default-output audio. On iOS WebKit that selected a nonmixing audio category.

## Fix

`sound-player.ts` uses the audio context for default output and reserves the media element for an explicitly selected sink. The default path mixes with other audio.

## How it was found

WebKit media logs on an iOS simulator identified the category difference.

## Prevention

`apps/web/src/features/notification-sounds/primitives/sound-player.test.ts` covers output selection and unlocking.

## Prior art

None found.

---
pr: 2527
title: "fix(call): do not drop audio when moving to messages/attachments"
date: 2026-04-13
area: "call"
crates: []
paths:
  - "js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx"
  - "js/app/packages/channel/Call/CallAudioSink.tsx"
  - "js/app/packages/channel/Call/CallOverlay.tsx"
  - "js/app/packages/channel/Call/TrackView.tsx"
  - "js/app/packages/channel/Call/index.ts"
severity: user-facing
source: enriched
---

# fix(call): do not drop audio when moving to messages/attachments

[#2527](https://github.com/macro-inc/macro/pull/2527), merged 2026-04-13.

## Symptom

Remote call audio stopped when a user switched from Call to Messages, Attachments, or Participants.

## Root cause

The channel tab switch unmounted `CallOverlay` and removed the audio elements it owned.

## Fix

Mount `CallAudioSink` above the tab switch in `NewChannelBlockAdapter.tsx`. It keeps remote microphone playback mounted across tab changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

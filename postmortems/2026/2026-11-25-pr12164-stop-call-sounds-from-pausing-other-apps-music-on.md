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
source: backfilled
---

# fix(calls): stop call sounds from pausing other apps' music on iPhone

[#12164](https://github.com/macro-inc/macro/pull/12164), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

On iPhone, music or podcasts from other apps paused as soon as the person touched Macro.

The call sound player lives in the app-wide call provider and unlocks audio on every tap. Where `HTMLMediaElement.setSinkId` exists (iOS WebKit 26 included), it routed cues through an `<audio>` element playing a `MediaStream` and started that element on the first tap. A playing media element makes WebKit set the iOS audio session to `MediaPlayback` (non-mixable, `LongFormAudio`), which interrupts other apps. The element was never paused, so the session stayed taken for the life of the app.

WebKit's media logs on an iOS 26.2 simulator, running this player in a WKWebView configured like the app's:

- An `AudioContext` alone (notification sounds, call cues to the default output): `setting category = AmbientSound`, which mixes with other audio.
- The routed element starting: `setting category = MediaPlayback, policy = LongFormAudio`.

Native code does not cause it: AVAudioSession is configured only for calls (`.playAndRecord` with `.mixWithOthers`), and haptics use `UIImpactFeedbackGenerator`.

## Fix

- `sound-player.ts`: call cues go through the media element only while a call has a speaker selected. Otherwise they go to the default output through the `AudioContext`. Choosing a speaker starts the element; clearing the selection (leaving the call resets it) pauses it and hands the audio session back.
- With the fix, the same simulator harness logs only `AmbientSound` for taps and cues, `MediaPlayback` while a call has a speaker selected, and `AmbientSound` again after leaving. The simulator does not model one app interrupting another's audio, so the actual music check needs a device.
- Desktop routing is unchanged: a selected speaker still uses the element and `setSinkId`; no selection still plays on the default device.
- Web-only, so it ships over the air; no native release needed.
- `docs/agent-guide/calls.md` notes that cues outside a call leave other apps' audio playing.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notification-sounds/primitives/sound-player.test.ts`

## Prior art

_not recorded_

---
pr: 4557
title: "fix(calls): call noise cancellation"
date: 2026-07-07
area: "calls"
crates: []
paths:
  - "js/app/packages/app/lib/analytics/app-events.ts"
  - "js/app/packages/channel/Call/CallContext.tsx"
  - "js/app/packages/channel/Call/LivekitJsCallController.ts"
  - "js/app/packages/channel/Call/call-audio-receiver-stats.ts"
  - "rust/cloud-storage/documents/src/domain/service.rs"
severity: user-facing
source: backfilled
---

# fix(calls): call noise cancellation

[#4557](https://github.com/macro-inc/macro/pull/4557), merged 2026-07-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

fix(calls): over-eager noise cancellation muddling voices

  Summary

  Users consistently reported muddled/garbled voices on calls. Investigation traced every audio-transforming stage to mic capture in packages/channel/Call/ (playback is bare track.attach(), the transcription agent is subscribe-only, and recording egress doesn't re-process audio). This PR fixes the capture-side bugs that cascade or misapply suppression, and adds the telemetry needed to attribute the remaining reports.

  Fixes

- Stop stacking suppression layers. Browser mode enabled noiseSuppression and voiceIsolation simultaneously — two platform suppression stages cascaded, attenuating voice exactly the way the Krisp path already guards against. voiceIsolation is now only the fallback when noiseSuppression is unsupported.
- Re-enable AGC outside Krisp mode. AGC was hard-disabled in every mode, but Krisp's guidance only covers the case where its filter is attached. In off/browser modes, AGC-off leaves quiet mics at low level, feeding low-SNR speech into suppression models and encoder VADs that then gate word onsets. AGC stays off under Krisp, on otherwise (matching browser and livekit-client defaults).
- Disable Opus DTX on published audio. Noise-suppressed audio has a near-silent noise floor, so the encoder's DTX (on by default) misreads quiet speech onsets as silence and clips first syllables. Bandwidth cost is negligible at speech bitrates; RED stays on.
- Keep echoCancellation constrained across mode changes. applyConstraints() replaces the track's entire constraint set, and nativeAudioProcessingConstraints omitted EC — every noise-suppression mode change silently dropped it to unconstrained.
- Serialize noise-suppression processor operations. ensureNoiseSuppressionOnMicTrack could run concurrently from background media setup, mute toggles, device switches, and the NS toggle — racing attach/detach could duplicate Krisp instances or land an attach after the user toggled suppression off. All processor work now runs through a promise-chain queue, and each queued run re-reads the persisted mode so the latest user intent always wins.
- Fix destroy-while-attached edge in the Krisp abort path. If the room/track went away mid-attach, we destroyed the processor while it was still wired into the track's audio graph; it's now detached via stopProcessor() first.
- Correct misleading republish comments. With stopMicTrackOnMute: false, setMicrophoneEnabled(true, opts) only unmutes a surviving publication and ignores capture options (verified against livekit-client 2.18) — the comments in switchAudioInput/toggleAudio claimed otherwise.

Telemetry (to attribute what's left)

- call_audio_processing — mic processing state on every transition (attach/detach/fallback/toggle), previously console.debug-only. Includes constraintMismatch (requested constraint differs from the track's reported settings — i.e. a toggle that silently no-oped) and sampleRate (≤16 kHz capture = Bluetooth HFP path, a

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/4557)._

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

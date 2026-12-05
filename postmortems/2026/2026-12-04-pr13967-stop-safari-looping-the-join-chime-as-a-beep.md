---
pr: 13967
title: "fix(calls): stop Safari looping the join chime as a beep"
date: 2026-12-04
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/notification-sounds/primitives/sound-player.ts"
  - "apps/web/src/features/notification-sounds/primitives/sound-player.test.ts"
  - "apps/web/src/features/notification-sounds/browser-test/fixture.tsx"
  - "apps/web/src/features/notification-sounds/browser-test/notification-sounds.browser.e2e.ts"
  - "docs/agent-guide/calls.md"
  - "postmortems/2026/2026-12-04-pr13967-stop-safari-looping-the-join-chime-as-a-beep.md"
severity: user-facing
source: written
---

# fix(calls): stop Safari looping the join chime as a beep

[#13967](https://github.com/macro-inc/macro/pull/13967), merged 2026-12-04.

## Symptom

People joining Macro calls, mostly guests on Safari, heard a constant beep from the moment they joined until another cue played, and often moved the call elsewhere.

## Root cause

With a speaker chosen and `HTMLMediaElement.setSinkId` available (Safari 18.4+, Chromium), call cues play through a `MediaStreamAudioDestinationNode` whose stream feeds an `<audio>` element. Every tone's `onended` disconnected its gain node from that destination. Safari loops the last few milliseconds such a stream received once its last input disconnects (WebKit bug 275656), so the join chime's 987.77 Hz tail repeated every 60 ms. The call keeps the context running, so nothing stopped it. Chromium has no such loop, which hid it from people testing on Chrome.

## Fix

`sound-player.ts` connects one gain node to the stream for the player's lifetime and schedules cues on it, so the stream never loses its input; it also pauses the speaker element before suspending the context and when Safari interrupts it (a phone call, Siri), since a context that stops rendering starves the element the same way. The next unlock starts the element again, as before.

## How it was found

A guest's screen recording of an affected call: its audio is an exact 60.0 ms repeat of a decaying 986.6 Hz sine, the tail of the join chime. Reading the cue playback graph led to the disconnect, and the WebKit bug describes the same repro.

## Prevention

`sound-player.test.ts` checks the speaker stream keeps one connected input after cues end and that the element pauses on suspend or an OS interruption and restarts for the next cue. The notification-sounds browser suite checks in Chromium that a chime reaches the chosen speaker and that its stream is silent once the chime ends. Neither runs Safari.

## Prior art

- [#11908](https://github.com/macro-inc/macro/pull/11908): fixed repeated ringing and coalesced overlapping cues; it left the beep source unconfirmed and did not touch the playback graph.
- [#10345](https://github.com/macro-inc/macro/pull/10345): added the join and leave chimes, routed to the call speaker, with the per-tone disconnect.

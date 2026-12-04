---
pr: 12215
title: "fix(notification-sounds): unlock audio only while sounds are on"
date: 2026-11-30
area: "notification-sounds"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/call-sound-player.ts"
  - "apps/web/src/features/notification-sounds/browser-test/fixture.tsx"
  - "apps/web/src/features/notification-sounds/browser-test/notification-sounds.browser.e2e.ts"
  - "apps/web/src/features/notification-sounds/primitives/sound-player.test.ts"
  - "apps/web/src/features/notification-sounds/primitives/sound-player.ts"
  - "apps/web/src/features/notification-sounds/primitives/sound-settings.ts"
  - "apps/web/src/features/notification-sounds/primitives/sound-unlock.test.ts"
  - "apps/web/src/features/notification-sounds/primitives/sound-unlock.ts"
  - "apps/web/src/features/notification-sounds/use-notification-sounds.test.ts"
  - "apps/web/src/features/notification-sounds/use-notification-sounds.ts"
  - "docs/agent-guide/calls.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(notification-sounds): unlock audio only while sounds are on

[#12215](https://github.com/macro-inc/macro/pull/12215), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Every trusted tap created and resumed an `AudioContext` for both in-app sound players (notification sounds and call join/leave cues), even with notification sounds off and no call running, and nothing ever suspended them. A running context holds the device's audio output. On iOS, WebKit does not interrupt a running `AudioContext` when the app goes to the background (its media log says `beginInterruption ... returning early because client says to override interruption`), so an app that was tapped once kept an active audio session in the background, a likely reason it stayed awake there.

## Fix

- `createSoundUnlock(player, wanted)`: a tap unlocks audio only while sounds are wanted. Notification sounds are wanted while they are on for this person on this device, following saves in this tab and in other tabs. Call cues are wanted while a browser call is starting (the optimistic join) or running, with Call sounds on. Turning sounds on, or tapping Join, unlocks inside that same tap (`navigator.userActivation.isActive`).
- Native call builds (CallKit on iOS, Telecom on Android) own the audio session and play no join/leave cues, so their calls never unlock the browser player.
- `createSoundPlayer`: the context keeps running only while sounds are wanted and the page is visible (`visibilitychange`, `pagehide`). Otherwise it suspends once the last tone ends, so a leave chime, a preview, or a cue that arrives while hidden still finishes. The next cue or tap resumes it. WebKit reports `running` until a suspend settles, so a cue arriving in that window still resumes.
- During a browser call in a hidden tab, each remote join or leave cue now resumes the suspended context first and is dropped if that takes over 250 ms. The call already holds the output device, so the resume is normally quick, but this is the one place the change could cost a cue.
- The call player stays in the call provider rather than mounting per call: the leave chime plays as the call state clears, and the controller takes its `playSound` when the provider is created. It creates no context until a call unlocks it.
- Docs: notification sounds and call sounds walkthroughs, and the web `AGENTS.md` rule.

Web only, so it ships over the air; no native release needed.

## How it was found

_not recorded_

## Prevention

- Unit tests for the gating, visibility, unlock-on-enable, and idle suspend/resume.
- The notification-sounds Playwright suite (Chromium desktop and phone, also run in WebKit desktop and iPhone) now checks that taps start no `AudioContext` with sounds off, that turning sounds on starts one that plays, that hiding the page suspends it (a cue while hidden plays and suspends again), that a tap resumes it, and that a stand-in call starts audio only while it runs and suspends after its leave chime.
- iOS 26.2 simulator, Mobile Safari: taps with sounds off log no WebKit media activity; turning sounds on starts the context with category `AmbientSound`; going to the Home screen pauses it and WebKit deactivates the audio session before the process suspends; it stays paused on return until the next tap.

## Prior art

_not recorded_

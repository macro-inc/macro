---
pr: 11499
title: "fix(calls): keep iOS quick calls and meeting links alive in the background"
date: 2026-12-03
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/CallSessionController.ts"
  - "apps/web/src/features/channel/Call/native-call-key.ts"
  - "apps/web/src/features/channel/Call/native-call-lifecycle.ts"
  - "apps/web/src/features/channel/Call/native-call-platform.ts"
  - "apps/web/src/features/channel/Call/primitives/use-active-call-companion.ts"
  - "apps/web/src/features/channel/Call/tests/active-call-companion-orphan.test.ts"
  - "apps/web/src/features/channel/Call/tests/call-session-controller.test.ts"
  - "apps/web/src/features/channel/Call/tests/native-call-lifecycle.test.ts"
  - "apps/web/src/features/channel/Call/tests/native-call-platform.test.ts"
  - "apps/web/src/features/channel/Call/tests/native-meeting-drawer.test.ts"
  - "apps/web/src/features/channel/Call/use-callkit.ts"
  - "apps/web/src/features/meetings/components/native-media-note.tsx"
  - "apps/web/src/features/meetings/context/meeting-session.ts"
  - "apps/web/src/features/meetings/core/meeting-media-path.test.ts"
  - "apps/web/src/features/meetings/core/meeting-media-path.ts"
  - "apps/web/src/features/meetings/meeting-route.tsx"
  - "apps/web/src/features/meetings/native-meeting-return.ts"
  - "apps/web/src/features/meetings/new-meeting-route.tsx"
  - "apps/web/src/features/meetings/primitives/meeting-session-owner.ts"
  - "apps/web/src/features/meetings/primitives/meeting-session.test.ts"
  - "apps/web/src/features/meetings/primitives/meeting-session.ts"
  - "apps/web/src/features/meetings/primitives/new-meeting.test.ts"
  - "apps/web/src/features/meetings/views/meeting-page-auth.test.tsx"
  - "apps/web/src/features/meetings/views/meeting-page.tsx"
  - "apps/web/src/features/meetings/views/native-meeting-call.tsx"
  - "apps/web/src/lib/i18n/locales/en/calls.ts"
  - "apps/web/src/lib/tauri/TauriProvider.tsx"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: backfilled
---

# fix(calls): keep iOS quick calls and meeting links alive in the background

[#11499](https://github.com/macro-inc/macro/pull/11499), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Calls in the iOS app drop as soon as the app is backgrounded (task: keep iOS quick calls and meeting links alive in the background).

## Fix

In the iOS app, a signed-in member's Quick Calls and meeting links without a channel now run on the native CallKit + LiveKit session channel calls use, keyed `meeting:<callId>` so the channel lifecycle ignores them. Guests, channel-linked meeting links, the web, desktop and Android keep browser media; JS only, no new native commands and no new feature flag (it rides the existing `ENABLE_CALLKIT`), so it ships over the air.

## How it was found

_not recorded_

## Prevention

- Unit tests: media-path decision (iOS member native; guest, channel-linked, web, desktop and Android browser), native connect under the meeting key, start timeout that never ends a newer call, Leave cancelling the wait, channel lifecycle ignoring meeting snapshots, drawer/PiP open returning to the meeting (channel calls unchanged), a native hang-up leaving without ending the native call twice, the native waiting room showing no mic or camera toggle and joining with what native starts with, no waiting-room capture while sign-in is unknown and release of any capture when the path turns native, and the island's Leave for an orphaned native meeting (traced, skipped while joining).
- Merged current main (one conflict, the English call strings, keeping both sides). Main's call recording settings, consent, and stop/resume landed since, so: a meeting that may ask for recording consent (its join asks, or a non-owner joins while the recording is stopped and a resume may ask) keeps browser media in the iOS app, because native media joins with the mic on and shows no consent notice; and the native meeting page shows the Recording pill with the owner's stop and resume confirms, kept current by the recording socket events, since the native call screen shows neither. Unit tests cover the consent media-path choice.
- Web type check, `just check`, and the Call, meetings, block-call, app, i18n and Tauri suites pass (1236 tests). New English strings only; translations follow in the periodic update.
- Native media starts with the mic on and camera off (no existing native command can mute), so on native media the waiting room offers no device choices and says so.
- Known gaps: channel-linked meeting links keep browser media (they can reach people outside the channel, who can't use the channel's join), so such a call still drops in the background unless joined from the channel; after the web view is reloaded mid-call, the meeting page can't re-adopt the native call (the island's Leave and the call screen still end it). Native iOS call ids are now compared lowercase, which also makes channel-call id comparisons match server ids.
- Not tested on a device: this machine has no iOS device or simulator. Needs a physical iPhone check per `docs/agent-guide/calls.md`: start a Quick Call and join a meeting link, background the app for a minute, return still connected; reopen from PiP and the drawer thumbnail; end from the drawer; in a recorded Quick Call, stop and resume the recording from the meeting page's pill; join a consent-asking meeting link and see the consent notice on browser media.
- Screenshots: the real `MeetingPage` (waiting room and in call) with `NativeMeetingCall` and the call chat, at 390x844 with touch and the app theme in headless Chromium, from a backend-free fixture with stubbed services (names fall back to addresses); taken before the merge, so they don't show the recording pill. Before: N/A, these screens are new.

## Prior art

_not recorded_

---
pr: 4476
title: "fix(ios): show channel name instead of participant in CallKit incoming call UI"
date: 2026-07-03
area: "ios"
crates: []
paths:
  - "js/app/tauri/callkit_plugin/ios/Sources/IncomingCallCoordinator.swift"
severity: user-facing
source: backfilled
---

# fix(ios): show channel name instead of participant in CallKit incoming call UI

[#4476](https://github.com/macro-inc/macro/pull/4476), merged 2026-07-03.

## Symptom

_not recorded_

## Root cause

Reported by Jacob in #bug-reports (2026-07-02): *"On iOS call sheet, says 'Teo Nys' instead of call with Macro. I accidentally joined huddle bc i thought teo was personally calling me."* Peter filed the task "ios callkit should show channel name, not participant" for this.

`localizedCallerName` is the headline CallKit renders on the incoming-call sheet. `remoteHandle` was already set to the channel name; this brings the visible label in line with it. The `channelName` field is already threaded through the push payload, so no plumbing changes — a one-line behavioral fix plus a comment.

## Fix

In the VoIP push handler (`IncomingCallCoordinator.swift`), set `CXCallUpdate.localizedCallerName` to the **channel name** (falling back to the caller name when the payload has no channel name), instead of always the participant who started the call.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

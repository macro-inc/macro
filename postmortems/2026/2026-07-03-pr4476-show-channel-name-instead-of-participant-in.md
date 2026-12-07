---
pr: 4476
title: "fix(ios): show channel name instead of participant in CallKit incoming call UI"
date: 2026-07-03
area: "ios"
crates: []
paths:
  - "js/app/tauri/callkit_plugin/ios/Sources/IncomingCallCoordinator.swift"
severity: user-facing
source: enriched
---

# fix(ios): show channel name instead of participant in CallKit incoming call UI

[#4476](https://github.com/macro-inc/macro/pull/4476), merged 2026-07-03.

## Symptom

The iOS incoming call sheet showed who started a group call, which could make it look like a personal call.

## Root cause

`IncomingCallCoordinator` assigned the initiator's name to `CXCallUpdate.localizedCallerName` even when the push payload contained a channel name.

## Fix

`js/app/tauri/callkit_plugin/ios/Sources/IncomingCallCoordinator.swift` uses the channel name for the headline when present. It falls back to the caller name for payloads without a channel name.

## How it was found

A user reported joining a group call after mistaking the incoming sheet for a personal call.

## Prevention

No new regression test added.

## Prior art

None found.

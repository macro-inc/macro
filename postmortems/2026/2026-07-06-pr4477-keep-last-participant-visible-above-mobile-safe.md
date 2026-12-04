---
pr: 4477
title: "fix(channels): keep last participant visible above mobile safe area"
date: 2026-07-06
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Participants/ParticipantsList.tsx"
severity: user-facing
source: backfilled
---

# fix(channels): keep last participant visible above mobile safe area

[#4477](https://github.com/macro-inc/macro/pull/4477), merged 2026-07-06.

## Symptom

_not recorded_

## Root cause

Reported by Wolf in #bug-reports (2026-07-03): *"cannot see bottom member in participants list"* (screenshot in thread). Peter filed the task "channel participants needs content inset bump."

The list is a virtualized `VList` filling the panel with no bottom inset, so on devices with a bottom safe area the final row sits under the home indicator. This follows the existing `MobileDrawerContent` pattern (`pb-(--safe-bottom)`, defined in `app/index.css`); the variable resolves to `0px` on desktop, so there's no change outside mobile/Tauri.

## Fix

Adds `pb-(--safe-bottom)` to the participants list scroll container (`ParticipantsList.tsx`) so the last member scrolls clear of the home-indicator safe area on mobile.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

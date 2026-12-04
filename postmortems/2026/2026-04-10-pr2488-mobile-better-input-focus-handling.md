---
pr: 2488
title: "fix[mobile]: better input focus handling"
date: 2026-04-10
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/useAppSquishHandlers.ts"
  - "js/app/packages/channel/Channel/create-inline-input-keyboard-handler.ts"
severity: user-facing
source: backfilled
---

# fix[mobile]: better input focus handling

[#2488](https://github.com/macro-inc/macro/pull/2488), merged 2026-04-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fix `useAppSquishHandler` to work for recent versions of mobile Safari. The visualViewport shrinking was no longer a reliable signal that the virtual keyboard had disappered.

Improved handling of inline input focus in channels. Much smoother on web mobile. Fixes main input disappearance bug in app.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

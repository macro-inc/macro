---
pr: 2677
title: "fix: ios dictation buffer"
date: 2026-04-20
area: "repo"
crates: []
paths:
  - "js/app/packages/channel/Input/ChannelInput.tsx"
severity: user-facing
source: backfilled
---

# fix: ios dictation buffer

[#2677](https://github.com/macro-inc/macro/pull/2677), merged 2026-04-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

iOS speech-to-text was repopulating the message input with old message after message send (but only on certain iOS versions). This hopefully fixes that.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

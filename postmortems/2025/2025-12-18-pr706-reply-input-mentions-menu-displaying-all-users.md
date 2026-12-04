---
pr: 706
title: "fix(channel): Reply input mentions menu displaying all users"
date: 2025-12-18
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/ReplyInputsPortaler.tsx"
severity: user-facing
source: backfilled
---

# fix(channel): Reply input mentions menu displaying all users

[#706](https://github.com/macro-inc/macro/pull/706), merged 2025-12-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The mentions menu in the reply input was displaying all contacts instead of just the channel participants. This was caused by not passing in the users to display for the mentions menu to `BaseInput`

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

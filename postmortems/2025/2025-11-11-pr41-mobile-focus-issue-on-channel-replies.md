---
pr: 41
title: "fix: mobile focus issue on channel replies"
date: 2025-11-11
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/BaseInput.tsx"
severity: user-facing
source: backfilled
---

# fix: mobile focus issue on channel replies

[#41](https://github.com/macro-inc/macro/pull/41), merged 2025-11-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Removed some logic that would blur a channel reply input when it was no longer on screen. This is no longer necessary, and may be a potential fix for the issue on mobile where reply input boxes could not be focused.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

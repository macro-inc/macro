---
pr: 401
title: "fix: Unable to create thread for message with deleted reply"
date: 2025-12-01
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
severity: user-facing
source: backfilled
---

# fix: Unable to create thread for message with deleted reply

[#401](https://github.com/macro-inc/macro/pull/401), merged 2025-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When trying to reply to a message with no active replies but deleted replies, it wouldn't do anything. This was just a bad check because sometimes the `threadChildren` array could be defined but empty

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

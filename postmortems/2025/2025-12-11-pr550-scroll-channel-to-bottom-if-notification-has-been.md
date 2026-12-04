---
pr: 550
title: "fix: scroll channel to bottom if notification has been deleted + notify user"
date: 2025-12-11
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: backfilled
---

# fix: scroll channel to bottom if notification has been deleted + notify user

[#550](https://github.com/macro-inc/macro/pull/550), merged 2025-12-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- scrolls channel to bottom if target message not found (in this case notification message was deleted)
- removes onlyBottom param and cleans up forceBottom
- adds toast indicating message not found

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

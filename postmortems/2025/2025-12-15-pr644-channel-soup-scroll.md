---
pr: 644
title: "fix: channel soup scroll"
date: 2025-12-15
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: backfilled
---

# fix: channel soup scroll

[#644](https://github.com/macro-inc/macro/pull/644), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

this pr fixes an issue where adding a new split would cause an existing channel split scroll state to unset. i also fix an issue in prod where the channel unsets. and there's another issue i fixed where clicking on a notificiation wouldn't flash the target message.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

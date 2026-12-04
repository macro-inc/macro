---
pr: 646
title: "fix: channel active message callout timeout directly after scroll"
date: 2025-12-15
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: backfilled
---

# fix: channel active message callout timeout directly after scroll

[#646](https://github.com/macro-inc/macro/pull/646), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

since onScrollEnd only gets fired if there's an actual scroll that happens and it's tough to know whether the `virtualHandle()?.scrollToIndex` call is a no-op, im just gonna do the easy fix of setting the timeout immediately after the scroll to index call. this might be a little off timing wise but since we're doing instant scroll it shouldnt be that noticeable anyways

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 2227
title: "fix: channels blanking and weird virtua scroll bug"
date: 2026-03-26
area: "repo"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/package.json"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: backfilled
---

# fix: channels blanking and weird virtua scroll bug

[#2227](https://github.com/macro-inc/macro/pull/2227), merged 2026-03-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Removes the virtua patch
- Bumps virtua to latest
- Updates current/old channel behavior to no longer be reversed
- Removes custom alignment logic for scrolling to message in current/old channel
- Adds a scroll to bottom on mount handler to make sure the scroll position starts at the bottom initially

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

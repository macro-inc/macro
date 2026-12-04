---
pr: 3333
title: "fix(channel): hide scroll-to-bottom while find bar is open"
date: 2026-05-18
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
severity: user-facing
source: backfilled
---

# fix(channel): hide scroll-to-bottom while find bar is open

[#3333](https://github.com/macro-inc/macro/pull/3333), merged 2026-05-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The find bar (top-right) and the scroll-to-bottom button (top-center) both render at the top of the message list and can visually collide. Hide the scroll-to-bottom button while the find bar is open.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

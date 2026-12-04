---
pr: 4452
title: "fix(channel): keep scroll-to-bottom pinned until content settles"
date: 2026-07-02
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/ThreadList.tsx"
severity: user-facing
source: backfilled
---

# fix(channel): keep scroll-to-bottom pinned until content settles

[#4452](https://github.com/macro-inc/macro/pull/4452), merged 2026-07-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Channel scroll-to-bottom landed short when the last message grew after virtua's ~150ms settle window (loading media, a new reaction, an opening reply input), since the scroller runs with `overflow-anchor: none` and nothing re-pins. Adds a bounded re-pin loop after the imperative scroll that holds the true bottom until content settles and releases on user scroll-up, covering the button, go-to-latest hotkey, sticky-scroll on new messages, and the iOS keyboard scroll.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

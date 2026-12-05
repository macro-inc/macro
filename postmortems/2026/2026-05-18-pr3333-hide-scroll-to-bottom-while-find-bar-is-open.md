---
pr: 3333
title: "fix(channel): hide scroll-to-bottom while find bar is open"
date: 2026-05-18
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
severity: user-facing
source: enriched
---

# fix(channel): hide scroll-to-bottom while find bar is open

[#3333](https://github.com/macro-inc/macro/pull/3333), merged 2026-05-18.

## Symptom

The channel find bar could collide visually with the scroll-to-bottom button.

## Root cause

In `channel/Channel/Channel.tsx`, the scroll-to-bottom overlay mounted independently of the find bar.

## Fix

The channel now gates `ScrollToBottomOverlay` on the find bar being closed. Only the find bar occupies that part of the message list while it is open.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

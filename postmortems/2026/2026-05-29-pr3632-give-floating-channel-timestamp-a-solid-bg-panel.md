---
pr: 3632
title: "fix: give floating channel timestamp a solid bg-panel background"
date: 2026-05-29
area: "repo"
crates: []
paths:
  - "js/app/packages/channel/Message/ChannelMessage.tsx"
severity: user-facing
source: enriched
---

# fix: give floating channel timestamp a solid bg-panel background

[#3632](https://github.com/macro-inc/macro/pull/3632), merged 2026-05-29.

## Symptom

Channel message text showed through the floating timestamp above the hover menu.

## Root cause

The hover-positioned wrapper in `ChannelMessage.tsx` had no background.

## Fix

Apply `bg-surface` and rounded corners on message hover. The floating timestamp now has an opaque surface.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

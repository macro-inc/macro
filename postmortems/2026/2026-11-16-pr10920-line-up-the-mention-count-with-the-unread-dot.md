---
pr: 10920
title: "fix(channels): line up the mention count with the unread dot"
date: 2026-11-16
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/ChannelPins.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelOption.tsx"
severity: user-facing
source: backfilled
---

# fix(channels): line up the mention count with the unread dot

[#10920](https://github.com/macro-inc/macro/pull/10920), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

A channel row in the Chat sidebar shows either an unread dot or a mention count in its trailing slot, and the two didn't line up down the list ([task](https://macro.com/app/task/01a1e58a-326b-70ac-8003-1562d2274902)). Measured with `getBoundingClientRect` in the live sidebar:

| Where | Dot center minus count center, before | After |
| --- | --- | --- |
| Desktop sidebar and favorite rows | 4px right | 0 |
| Phone favorite pins | 7px left, 3px up (count was a 28×20 oval) | 0 (count is a 20px circle) |

The dot sat flush right while a one-digit count is 16px wide. The pin count used `box-content`, so its `px-1` padding and border added to `min-w-4`.

## Fix

- `rail/ChannelOption.tsx`, `rail/ChannelFavoriteRows.tsx`: the unread dot gets `mx-1`, so it centers in a one-digit count's 16px slot. Neighbors in the slot (timestamp, muted icon, call badge) also stop shifting between the two states.
- `ChannelPins.tsx`: the count is a 20px border-box circle (`h-5 min-w-5 border-2`) at `top-px left-px`, centered on the dot's center.
- Layout only: when each badge shows and what it counts are unchanged. Wider counts (`9+`) still grow from the same edge as before.
- Phone channel list rows and the original rail's Recent cards are left alone: they place the dot (leading) and the count (trailing) in different spots by design.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

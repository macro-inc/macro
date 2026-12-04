---
pr: 10143
title: "fix(channels): show the hover timestamp left of the unread dot"
date: 2026-11-09
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/rail/ChannelOption.tsx"
severity: user-facing
source: backfilled
---

# fix(channels): show the hover timestamp left of the unread dot

[#10143](https://github.com/macro-inc/macro/pull/10143), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

Hovering a channel row in the Chat sidebar reveals the latest message time.
It was rendered after the unread dot, so the dot (and the muted and call
indicators) jumped left on every hover. The dot should stay put, with the
timestamp appearing to its left.

Task: https://macro.com/app/task/01a1c111-3da8-76c8-8749-f85044f40c43

## Fix

- `ChannelOption.tsx`: the hover timestamp now leads the row's trailing
  group, so the muted icon, call indicator, and unread dot keep their
  position when it appears. Rows without a dot show the timestamp at the
  trailing edge as before; the channel name still truncates to make room.
- Both the original and the sectioned Chat sidebars render rows through
  this component. Touch layouts never show the hover timestamp, so they are
  unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

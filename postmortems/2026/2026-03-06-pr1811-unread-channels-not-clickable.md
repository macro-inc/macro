---
pr: 1811
title: "fix(sidebar): unread channels not clickable"
date: 2026-03-06
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): unread channels not clickable

[#1811](https://github.com/macro-inc/macro/pull/1811), merged 2026-03-06.

## Symptom

Clicking an unread channel row in the sidebar did not open the channel.

## Root cause

`ChannelGroupItem` in `channels-unread-widget.tsx` was a styled `div` with no navigation handler.

## Fix

The row is now an anchor-backed `Button` with a channel URL. Its click handler opens the channel through `openWithSplit` and uses Shift to request a new split.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

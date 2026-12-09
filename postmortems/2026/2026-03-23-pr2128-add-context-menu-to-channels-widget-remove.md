---
pr: 2128
title: "fix(sidebar): add context menu to channels widget, remove draggable"
date: 2026-03-23
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): add context menu to channels widget, remove draggable

[#2128](https://github.com/macro-inc/macro/pull/2128), merged 2026-03-23.

## Symptom

The unread channels widget lacked a menu for choosing where to open a channel.

## Root cause

`ChannelGroupItem` in `channels-unread-widget.tsx` had no context-menu actions for split selection.

## Fix

The widget adds context-menu actions to open channels in the current split or a new split. It checks whether another split can be appended and disables native dragging on the row.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

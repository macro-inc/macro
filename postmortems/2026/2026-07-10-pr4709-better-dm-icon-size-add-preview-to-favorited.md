---
pr: 4709
title: "fix(sidebar): better dm icon size, add preview to favorited channels"
date: 2026-07-10
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/app-sidebar/favorites-section.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): better dm icon size, add preview to favorited channels

[#4709](https://github.com/macro-inc/macro/pull/4709), merged 2026-07-10.

## Symptom

Favorited channels lacked a message preview in the sidebar.

## Root cause

`favorites-section.tsx` did not render a channel message preview for favorites.

## Fix

`favorites-section.tsx` adds a channel preview with navigation to the selected message. `channels-unread-widget.tsx` switches the channel glyph to a smaller shared `EntityIcon` and removes custom lettering.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

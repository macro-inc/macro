---
pr: 1981
title: "Fix notification-triggered search reloads and sidebar flicker"
date: 2026-03-16
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# Fix notification-triggered search reloads and sidebar flicker

[#1981](https://github.com/macro-inc/macro/pull/1981), merged 2026-03-16.

## Symptom

Incoming notifications could restart unrelated searches, reorder the sidebar's unread channel list, or briefly mark an open channel unread.

## Root cause

Notification handlers invalidated all Soup queries, and `ChannelsUnreadWidget` derived its ordering from live notification data without excluding open splits.

## Fix

Use `refetchSoupEntity` and `invalidateSoupEntity` for the affected entity. In `js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx`, preserve order across count changes and exclude channels open in splits.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

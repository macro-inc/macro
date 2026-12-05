---
pr: 9925
title: "fix(notifications-inbox): keep Mark done in one place on every card"
date: 2026-11-06
area: "notifications-inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/components/notification-row.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(notifications-inbox): keep Mark done in one place on every card

[#9925](https://github.com/macro-inc/macro/pull/9925), merged 2026-11-06.

## Symptom

Mark Done appeared at different horizontal positions on notification cards depending on read state and stacking.

## Root cause

In `notification-row.tsx`, the hovered action replaced the timestamp, whose distance from the edge depended on the caret and unread dot after it.

## Fix

Give the action a fixed slot before the unread dot and reserve that dot's space on read cards. Keep the timestamp visible on hover.

## How it was found

The PR measured different button offsets across read, unread, single, and stacked cards.

## Prevention

No new regression test added.

## Prior art

None found.

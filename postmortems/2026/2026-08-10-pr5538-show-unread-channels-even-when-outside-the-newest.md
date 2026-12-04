---
pr: 5538
title: "fix(sidebar): show unread channels even when outside the newest 100"
date: 2026-08-10
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/sidebar/channels-recent-widget.tsx"
severity: user-facing
source: backfilled
---

# fix(sidebar): show unread channels even when outside the newest 100

[#5538](https://github.com/macro-inc/macro/pull/5538), merged 2026-08-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Ensures that channels with unread notifications always appear in the recent channels sidebar widget, even if they fall outside the main query's newest-RECENT_CHANNELS_LIMIT window.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

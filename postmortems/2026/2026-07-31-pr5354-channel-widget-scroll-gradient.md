---
pr: 5354
title: "fix(sidebar): channel widget scroll gradient"
date: 2026-07-31
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/sidebar/channels-recent-widget.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): channel widget scroll gradient

[#5354](https://github.com/macro-inc/macro/pull/5354), merged 2026-07-31.

## Symptom

_not recorded_

## Root cause

The recent channels widget did not track whether its list had content above or below the visible area.

## Fix

`channels-recent-widget.tsx` computes top and bottom overflow from the scroll position. It schedules updates on animation frames and uses those values to show scroll gradients.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

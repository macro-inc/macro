---
pr: 9198
title: "fix(channels): keep the narrow Chat sidebar open when switching tabs"
date: 2026-10-30
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): keep the narrow Chat sidebar open when switching tabs

[#9198](https://github.com/macro-inc/macro/pull/9198), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In a narrow split, switching tabs in the Chat sidebar (All, Recent, Threads) closed the navigation overlay. Chat folded the Threads tab into `asideRequired`, and the view shell resets the narrow overlay whenever anything that prop reads changes, so every tab switch reset it to closed. Threads now uses `asidePinned`, which still docks the rail with no hide control at desktop width but leaves the narrow overlay alone; `asideRequired` reads only the selection, so picking a conversation still closes the overlay.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ViewShell.test.tsx`

## Prior art

_not recorded_

---
pr: 9045
title: "fix(toast): style the close button as a corner notch"
date: 2026-10-28
area: "toast"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
  - "apps/web/src/lib/core/component/Toast/toast.css"
severity: user-facing
source: enriched
---

# fix(toast): style the close button as a corner notch

[#9045](https://github.com/macro-inc/macro/pull/9045), merged 2026-10-28.

## Symptom

The notification close button projected beyond the card corner as a circle.

## Root cause

The shared `toast.css` style translated the button out of the card corner and `Toast.tsx` used a larger close glyph.

## Fix

Restyle the close control as a 23-pixel top-right notch with inward borders. Reduce the glyph to fit and apply hover styles only on hover-capable devices.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

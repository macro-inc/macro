---
pr: 8008
title: "fix(settings): render App Store as plain text on Mobile App page"
date: 2026-10-13
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/MobileApp.tsx"
severity: user-facing
source: enriched
---

# fix(settings): render App Store as plain text on Mobile App page

[#8008](https://github.com/macro-inc/macro/pull/8008), merged 2026-10-13.

## Symptom

The Mobile App settings caption opened an external store link when clicked, even though the adjacent QR code already provided that destination.

## Root cause

`MobileApp.tsx` rendered the App Store words as an anchor with link styling.

## Fix

`MobileApp.tsx` removes the anchor and renders the two-line caption as plain text. The QR code remains the store entry point on that card.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

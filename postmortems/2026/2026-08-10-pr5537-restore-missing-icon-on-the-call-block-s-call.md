---
pr: 5537
title: "fix(ui): restore missing icon on the call block's Call Again button"
date: 2026-08-10
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Button.tsx"
severity: user-facing
source: enriched
---

# fix(ui): restore missing icon on the call block's Call Again button

[#5537](https://github.com/macro-inc/macro/pull/5537), merged 2026-08-10.

## Symptom

The Call Again button in the call block header appeared as an empty square.

## Root cause

The `icon-xs` button in `Button.tsx` applied 11 pixels of padding on both sides of a 20-pixel box, leaving the SVG no width.

## Fix

Change the variant's padding to `p-0.5` while keeping its dimensions. The phone icon has room to render.

## How it was found

The PR body records a Chromium check that measured the icon at zero width before the change.

## Prevention

No new regression test added.

## Prior art

None found.

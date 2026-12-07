---
pr: 14441
title: "fix(marketing): show both sides of feature demo previews"
date: 2026-12-07
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/src/features/marketing/components/tutorial-video-dialog.css"
  - "apps/marketing/src/features/marketing/components/tutorial-video-embed.css"
severity: user-facing
source: written
---

# fix(marketing): show both sides of feature demo previews

[#14441](https://github.com/macro-inc/macro/pull/14441).

## Symptom

Feature-page demo previews cut off the app sidebar and showed uneven corners.

## Root cause

The dark preview window started 13% outside the stage and occupied 110% of its width. The video dialog also applied its margins and corner radius to the embedded stage through a shared class selector.

## Fix

Use equal inline insets for both preview themes, match the homepage corner sizes, and scope dialog stage margins and rounding to the dialog.

## How it was found

A visual report showed the missing left edge. Inspecting the poster and stage styles identified the overflow and the selector collision.

## Prevention

The marketing README now specifies equal gutters and the expected corner sizes. Browser measurements verified both edges on Agents and CRM at 390px and 1440px. These layout measurements were checked manually.

## Prior art

[#12230](https://github.com/macro-inc/macro/pull/12230) added equal wallpaper gutters to light previews while retaining the oversized dark preview.

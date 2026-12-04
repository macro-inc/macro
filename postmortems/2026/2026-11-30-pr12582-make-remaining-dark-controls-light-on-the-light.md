---
pr: 12582
title: "fix(website): make remaining dark controls light on the light palette"
date: 2026-11-30
area: "website"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/scripts/capture-app-screens.mjs"
  - "apps/marketing/scripts/verifyProductPages.ts"
  - "apps/marketing/src/features/marketing/components/TutorialVideoDialog.tsx"
  - "apps/marketing/src/features/setup/cream-preview.css"
severity: user-facing
source: enriched
---

# fix(website): make remaining dark controls light on the light palette

[#12582](https://github.com/macro-inc/macro/pull/12582), merged 2026-11-30.

## Symptom

Several controls on the light marketing palette still used dark glass, including tour navigation and video controls.

## Root cause

The cream theme did not override the dark glass styling used by those surfaces.

## Fix

`cream-preview.css` adds shared light-control tokens and applies them to the affected controls and dialog. `TutorialVideoDialog.tsx` draws the play disc in `currentColor` so both palettes have matching contrast.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#7907](https://github.com/macro-inc/macro/pull/7907): Introduced the cream palette across the site.
- [#9993](https://github.com/macro-inc/macro/pull/9993): Changed related marketing controls.

---
pr: 1875
title: "fix(icon): update some animated icons"
date: 2026-03-10
area: "icon"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/macro-icons/wide/animating/email.tsx"
  - "js/app/packages/macro-icons/wide/animating/filter.tsx"
  - "js/app/packages/macro-icons/wide/animating/search.tsx"
  - "js/app/packages/macro-icons/wide/animating/sidebar.tsx"
  - "js/app/packages/macro-icons/wide/animating/sort.tsx"
  - "js/app/packages/macro-icons/wide/filter.svg"
  - "js/app/packages/macro-icons/wide/sort.svg"
severity: user-facing
source: backfilled
---

# fix(icon): update some animated icons

[#1875](https://github.com/macro-inc/macro/pull/1875), merged 2026-03-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- re-implement animated email icon using WAAPI to make it smoother
- rename filter icon to sort
- change ~~filter~~sort icon animation to evoke sorting
- change search animation to have magnifying glass morph into crosshairs

Preview icons: https://aidan-update-animated-icons-07p9if.preview.macro.com/app/component/icon-gallery

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

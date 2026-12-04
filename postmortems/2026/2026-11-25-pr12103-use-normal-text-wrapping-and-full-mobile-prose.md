---
pr: 12103
title: "fix(website): use normal text wrapping and full mobile prose width"
date: 2026-11-25
area: "website"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/features/marketing/components/homepage/homepage-founder-letter.css"
  - "apps/marketing/src/features/marketing/components/homepage/homepage-sections.css"
  - "apps/marketing/src/features/marketing/components/product-feature-section.css"
severity: user-facing
source: backfilled
---

# fix(website): use normal text wrapping and full mobile prose width

[#12103](https://github.com/macro-inc/macro/pull/12103), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Safari's `text-wrap: pretty` aggressively shortens earlier lines and breaks prematurely around inline `.product-mention-line` icon spans, while mobile section prose had an extra `8px` side inset narrower than the surrounding graphics.

## Fix

- Switch section intro, caption, and founder-letter paragraphs from `text-wrap: pretty` to `text-wrap: wrap` in `product-feature-section.css` and `homepage-founder-letter.css`.
- Set mobile `--product-feature-intro-width` and `.homepage-modules` to `100%` and mobile `.homepage-founder-letter` width to `min(540px, calc(100% - 32px))` so all mobile prose aligns flush with the `16px` hero and graphic edges.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

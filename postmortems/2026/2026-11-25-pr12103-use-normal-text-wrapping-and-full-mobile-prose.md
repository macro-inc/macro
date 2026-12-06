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
source: enriched
---

# fix(website): use normal text wrapping and full mobile prose width

[#12103](https://github.com/macro-inc/macro/pull/12103), merged 2026-11-25.

## Symptom

Safari wrapped homepage prose prematurely around inline product icons. Mobile text was also inset farther than nearby graphics.

## Root cause

The homepage used `text-wrap: pretty`, and mobile modules and founder-letter widths included an extra inset.

## Fix

The marketing CSS uses normal wrapping for intros, captions, and letter paragraphs. Mobile feature and letter widths align the prose with the existing graphic edges.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 13383
title: "fix(marketing): refine homepage typography and preview shadows"
date: 2026-12-03
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/features/marketing/components/homepage/homepage-founder-letter.css"
  - "apps/marketing/src/features/marketing/components/homepage/homepage-screen.css"
  - "apps/marketing/src/features/marketing/components/homepage/homepage-sections.css"
  - "apps/marketing/src/features/marketing/components/homepage/macro-homepage.css"
  - "apps/marketing/src/features/marketing/components/product-feature-section.css"
  - "apps/marketing/src/features/setup/Homepage.tsx"
severity: user-facing
source: enriched
---

# fix(marketing): refine homepage typography and preview shadows

[#13383](https://github.com/macro-inc/macro/pull/13383), merged 2026-12-03.

## Symptom

Homepage text was difficult to read on phones, and actions on dark screenshot previews were hard to distinguish.

## Root cause

The hero used tight mobile typography, the founder letter defined separate prose styles, and the preview controls had a lighter shadow.

## Fix

Increase mobile hero line height and let the description wrap naturally. Share introduction typography with the founder letter and deepen controls' shadows in `homepage-screen.css`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#12103](https://github.com/macro-inc/macro/pull/12103): Previously adjusted website text wrapping and mobile prose widths.
- [#12230](https://github.com/macro-inc/macro/pull/12230): Refined the palette and screenshot control styling.

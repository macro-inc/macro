---
pr: 8470
title: "fix(marketing): tighten mobile preview spacing and correct divider"
date: 2026-10-21
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/src/features/marketing/components/homepage-closing-content.css"
  - "apps/marketing/src/features/marketing/components/homepage-collaborative-doc.css"
severity: user-facing
source: backfilled
---

# fix(marketing): tighten mobile preview spacing and correct divider

[#8470](https://github.com/macro-inc/macro/pull/8470), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

The mobile document preview kept empty fade space above its links, and the blog divider correction retained the lower footer line instead of the final row border.

## Fix

- Shorten the mobile homepage document frame from 560px to 420px.
- Keep the final blog-row divider and hide the adjacent footer rule on mobile.
- Document the intended spacing and divider ownership.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

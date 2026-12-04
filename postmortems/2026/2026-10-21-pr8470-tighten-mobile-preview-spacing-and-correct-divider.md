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
source: enriched
---

# fix(marketing): tighten mobile preview spacing and correct divider

[#8470](https://github.com/macro-inc/macro/pull/8470), merged 2026-10-21.

## Symptom

The mobile homepage showed empty fade space above its document preview links, and the blog section retained the wrong divider.

## Root cause

`homepage-collaborative-doc.css` retained a 560-pixel frame after the mobile version-history band was hidden. The mobile closing styles retained the footer rule at the blog boundary.

## Fix

The mobile document frame is 420 pixels high. `homepage-closing-content.css` preserves the last blog row's divider and hides the adjacent footer rule.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8465](https://github.com/macro-inc/macro/pull/8465): Earlier mobile homepage demo and navigation adjustments.

---
pr: 10711
title: "fix(web): keep the inactive split's theme tint in Chrome"
date: 2026-11-13
area: "web"
crates:
  - "marketing"
  - "web"
paths:
  - ".agents/rules/web/ui.md"
  - "apps/marketing/src/styles/site-ui.css"
  - "apps/web/src/index.css"
severity: user-facing
source: enriched
---

# fix(web): keep the inactive split's theme tint in Chrome

[#10711](https://github.com/macro-inc/macro/pull/10711), merged 2026-11-13.

## Symptom

Inactive desktop splits could appear pink in some light themes in Chrome.

## Root cause

The relative OKLCH expression kept chroma but received a missing hue when Chrome converted a near-neutral sRGB surface.

## Fix

Use relative OKLab in the web and marketing stylesheets. Lower lightness while keeping the two chromatic coordinates so the tint survives.

## How it was found

_not recorded_

## Prevention

Record the surface lightness rule in `.agents/rules/web/ui.md`.

## Prior art

- [#6958](https://github.com/macro-inc/macro/pull/6958): Introduced the inactive split color treatment.

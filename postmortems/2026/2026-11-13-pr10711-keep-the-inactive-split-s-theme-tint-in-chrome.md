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
source: backfilled
---

# fix(web): keep the inactive split's theme tint in Chrome

[#10711](https://github.com/macro-inc/macro/pull/10711), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

With two desktop splits open, the inactive split turned pink in the Satsuma,
Lapis and Flora light themes. Macro Light looked right. The CSS has not changed
since #6958; Chrome did. The rule darkens the panel with
`oklch(from <surface-1> calc(l - 0.025) c h)`. Chrome 157 marks the hue of a
near-neutral sRGB color as missing when it converts it to OKLCH, and `h` passes
that on as 0deg while chroma stays:

```
oklch(from rgb(240 238 230) l c h)
  Chrome 157    -> oklch(0.948 0.0109 none)   (paints at hue 0)
  Chromium 151  -> oklch(0.948 0.0109 94.9)
```

This works around a Chromium bug, fixed in Chrome 160: OKLCH treated chroma
below 0.02 as achromatic and dropped the hue. OKLab keeps the result identical
in every browser.

Satsuma, Lapis and Flora author their surfaces as `color-mix(in srgb, …)`, so
the source is an sRGB color with a small warm, cool or green chroma, and the
inactive split came out pink. Macro Light's gray surfaces have no chroma, and
Paper and Decepticon author `oklch()` directly, so they were unaffected.

Task: https://macro.com/app/task/01a1d5c5-94ad-73bf-80d6-797faed19d17

## Fix

- `.split-panel-inactive` lowers lightness in OKLab:
  `oklab(from … calc(l - 0.025) a b)`. OKLab has the same `l` and no hue
  channel, so the result is the intended darker shade with the theme's own
  tint, the same in Chrome 157, Chromium 151 and WebKit.
- The marketing site's copy of the rule (`site-ui.css`) gets the same change.
- `.agents/rules/web/ui.md`: shift a surface's lightness with `oklab(from …)`,
  not `oklch(from … c h)`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

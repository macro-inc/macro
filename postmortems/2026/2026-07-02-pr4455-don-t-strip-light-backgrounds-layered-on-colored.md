---
pr: 4455
title: "fix(email): don't strip light backgrounds layered on colored elements"
date: 2026-07-02
area: "email"
crates: []
paths:
  - "js/app/packages/core/email/tests/transform-email-colors.test.ts"
  - "js/app/packages/core/email/transform-email-colors.ts"
severity: user-facing
source: backfilled
---

# fix(email): don't strip light backgrounds layered on colored elements

[#4455](https://github.com/macro-inc/macro/pull/4455), merged 2026-07-02.

## Symptom

Some HTML emails render buttons with invisible text. Example: Superhuman's NPS survey email, where the "Very disappointed" / "Somewhat disappointed" / "Not disappointed" buttons appear as solid blue chips with no visible label.

These buttons use a common email-HTML trick to fake a 1px border:

```html
<div style="background:#51b1e7;padding:1px;border-radius:4px">   
  <a style="color:#51b1e7 !important;background-color:#e4ecf2"> 
```

`stripContentBackgrounds` in `processEmailColors` removes any background lighter than OKLCH L 0.85, assuming light = page chrome. The anchor's `#e4ecf2` face (L=0.939) gets stripped, exposing the wrapper's `#51b1e7` (L=0.725, kept) directly behind text that is also `#51b1e7` — identical colors, invisible in both themes. The contrast-fix pass then skips these text nodes because it finds an opaque ancestor background and "trusts the sender's choices" — a background the sender never intended text to sit on.

## Root cause

_not recorded_

## Fix

Before stripping a light background, check whether an opaque ancestor background remains. Since the tree walker visits parents before children, any opaque ancestor background at that point is one the pass kept (colored/dark) — so a light background layered on it is content (a button face, a card on a banner), not page chrome, and is left alone.

Behavior preserved in both directions:

- Light/white page wrappers with nothing opaque behind them are still stripped, so emails blend into the theme panel.
- Nested light-on-light still strips fully: once the outer light background is stripped, the inner one sees no opaque ancestor and strips too.

## How it was found

_not recorded_

## Prevention

Added unit tests for `stripContentBackgrounds` (jsdom), including a reproduction of the 1px-border button trick with the exact colors from the offending email.

## Prior art

_not recorded_

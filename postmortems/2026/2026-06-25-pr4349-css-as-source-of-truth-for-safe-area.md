---
pr: 4349
title: "fix(ios soup): css as source of truth for safe area"
date: 2026-06-25
area: "ios soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(ios soup): css as source of truth for safe area

[#4349](https://github.com/macro-inc/macro/pull/4349), merged 2026-06-25.

## Symptom

_not recorded_

## Root cause

`SoupList` sized the mobile spacer from the split panel's computed content offset.

## Fix

Give the spacer a CSS height from `--mobile-content-inset-top` and measure the element in `soup-view.tsx`. Use the measured height for calculations, with the split panel offset as a fallback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

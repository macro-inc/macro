---
pr: 37
title: "fix(css): add comment color back to global css"
date: 2025-11-10
area: "css"
crates: []
paths:
  - "js/app/packages/app/index.css"
severity: user-facing
source: enriched
---

# fix(css): add comment color back to global css

[#37](https://github.com/macro-inc/macro/pull/37), merged 2025-11-10.

## Symptom

The global theme did not supply a comment color.

## Root cause

The theme token declarations in `js/app/packages/app/index.css` omitted `--theme-comment`.

## Fix

Define `--theme-comment` in `js/app/packages/app/index.css`. It takes lightness and chroma from `--a0` and uses a 90-degree hue.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

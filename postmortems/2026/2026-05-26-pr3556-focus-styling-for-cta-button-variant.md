---
pr: 3556
title: "fix(ui): focus styling for `cta` button variant"
date: 2026-05-26
area: "ui"
crates: []
paths:
  - "js/app/packages/ui/components/Button.tsx"
severity: user-facing
source: enriched
---

# fix(ui): focus styling for `cta` button variant

[#3556](https://github.com/macro-inc/macro/pull/3556), merged 2026-05-26.

## Symptom

CTA buttons had no variant-specific keyboard focus background.

## Root cause

The `cta` entry in `Button.tsx` defined hover and active colors but omitted `focus-visible`.

## Fix

Add `focus-visible:bg-accent/90` to the CTA variant. Keyboard focus now applies the accent shade.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

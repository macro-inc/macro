---
pr: 3237
title: "fix(pdf): markup btns can click"
date: 2026-05-13
area: "pdf"
crates: []
paths:
  - "js/app/packages/block-pdf/component/MarkupToolbar.tsx"
severity: user-facing
source: enriched
---

# fix(pdf): markup btns can click

[#3237](https://github.com/macro-inc/macro/pull/3237), merged 2026-05-13.

## Symptom

Clicks on PDF markup toolbar buttons could fail to trigger them.

## Root cause

The wrapper in `js/app/packages/block-pdf/component/MarkupToolbar.tsx` stopped click propagation.

## Fix

Remove the wrapper's `stopPropagation` handler. Button clicks can now reach delegated click handlers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 4594
title: "fix(block-unknown): constrain share/download icon size"
date: 2026-07-08
area: "block-unknown"
crates: []
paths:
  - "js/app/packages/block-unknown/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix(block-unknown): constrain share/download icon size

[#4594](https://github.com/macro-inc/macro/pull/4594), merged 2026-07-08.

## Symptom

The Share and Download icons and labels extended beyond the buttons in the unavailable-preview screen.

## Root cause

The default button size did not bound child SVGs, and those SVGs used percentage dimensions.

## Fix

Apply `size-4` to both icons in `block-unknown/component/Block.tsx`. The icons fit alongside their labels.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

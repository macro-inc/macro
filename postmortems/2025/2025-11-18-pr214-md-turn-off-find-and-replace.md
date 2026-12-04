---
pr: 214
title: "fix [md] - turn off find and replace"
date: 2025-11-18
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-md/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix [md] - turn off find and replace

[#214](https://github.com/macro-inc/macro/pull/214), merged 2025-11-18.

## Symptom

Using find in a Markdown block could cause the block to unload.

## Root cause

The find and replace controls in `Block.tsx` were rendered whenever the block was outside the instructions view. The cause of the unload is _not recorded_.

## Fix

Make the find and replace render condition false in `Block.tsx`. This disables the affected controls pending a fix for the unload.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

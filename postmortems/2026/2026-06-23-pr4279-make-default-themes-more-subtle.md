---
pr: 4279
title: "fix(themes): make default themes more subtle"
date: 2026-06-23
area: "themes"
crates: []
paths:
  - "js/app/packages/theme/constants.ts"
severity: user-facing
source: enriched
---

# fix(themes): make default themes more subtle

[#4279](https://github.com/macro-inc/macro/pull/4279), merged 2026-06-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`theme/constants.ts` adjusts depth, lightness, and chroma in `DEFAULT_THEMES`. The revised palettes use more neutral surfaces and subtler accents.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2992](https://github.com/macro-inc/macro/pull/2992): Earlier adjustment to the same default theme palette values.

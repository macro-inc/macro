---
pr: 2604
title: "fix(search): highlight correct term in sender name for contact searches"
date: 2026-04-15
area: "search"
crates: []
paths:
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: backfilled
---

# fix(search): highlight correct term in sender name for contact searches

[#2604](https://github.com/macro-inc/macro/pull/2604), merged 2026-04-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fixes sender name highlighting when searching by contact (e.g. `@jacob`) 
- The old code split the raw highlighted sender string on whitespace, producing terms like `<macro_em>jacob</macro_em>` (doesn't match anything) and `beckerman` (matches the wrong word)
- Now uses `extractSearchTerms()` to properly extract only the text within `<macro_em>` tags, so "Jacob" gets highlighted instead of "Beckerman"

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

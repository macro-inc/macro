---
pr: 3622
title: "fix(ui): stupid scroll hammer"
date: 2026-05-28
area: "ui"
crates: []
paths:
  - "js/app/packages/app/index.css"
severity: user-facing
source: enriched
---

# fix(ui): stupid scroll hammer

[#3622](https://github.com/macro-inc/macro/pull/3622), merged 2026-05-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`app/index.css` removes the root `overscroll-behavior: none` rule. Apply `scrollbar-width: none` with a low-specificity selector covering all elements instead of styling only the root.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 1458
title: "fix(soup): fix rename not updating soup and filters not restoring on navigate"
date: 2026-02-10
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): fix rename not updating soup and filters not restoring on navigate

[#1458](https://github.com/macro-inc/macro/pull/1458), merged 2026-02-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fixes rename not updating soup
- Fixes navigating back from block not restoring soup state filters

This does cause a regression for the performance of switching between inbox/other

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

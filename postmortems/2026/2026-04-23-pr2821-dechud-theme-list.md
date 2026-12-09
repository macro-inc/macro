---
pr: 2821
title: "fix(ui): dechud theme list"
date: 2026-04-23
area: "ui"
crates: []
paths:
  - "js/app/packages/block-theme/components/ThemeList.tsx"
severity: user-facing
source: enriched
---

# fix(ui): dechud theme list

[#2821](https://github.com/macro-inc/macro/pull/2821), merged 2026-04-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In `block-theme/components/ThemeList.tsx`, the theme list updates its backgrounds, row gaps, and item class construction. It still marks the current theme when it is saved.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

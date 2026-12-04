---
pr: 4513
title: "fix: default sidebar to expanded for new desktop users"
date: 2026-07-06
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
severity: user-facing
source: enriched
---

# fix: default sidebar to expanded for new desktop users

[#4513](https://github.com/macro-inc/macro/pull/4513), merged 2026-07-06.

## Symptom

A new desktop user saw the icon-only sidebar on first load.

## Root cause

The persisted sidebar signal in `Layout.tsx` defaulted to `slim` when local storage had no value.

## Fix

Set the desktop default to `expanded`. Existing saved preferences still take precedence.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

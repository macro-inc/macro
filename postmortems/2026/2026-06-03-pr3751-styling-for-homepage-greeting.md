---
pr: 3751
title: "fix(style): styling for homepage greeting"
date: 2026-06-03
area: "style"
crates: []
paths:
  - "js/app/packages/app/component/home/home.tsx"
severity: user-facing
source: enriched
---

# fix(style): styling for homepage greeting

[#3751](https://github.com/macro-inc/macro/pull/3751), merged 2026-06-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`HomeContent` in `home.tsx` uses sentence case for the time-dependent greeting. Its heading switches from medium-weight serif styling to the default font at normal weight.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

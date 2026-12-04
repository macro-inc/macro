---
pr: 2084
title: "fix: split header right styling"
date: 2026-03-20
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
severity: user-facing
source: backfilled
---

# fix: split header right styling

[#2084](https://github.com/macro-inc/macro/pull/2084), merged 2026-03-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

https://github.com/macro-inc/macro/pull/2082 fixes a crash caused by using Show directly inside a a portal mount. This PR maintains that fix, while correctly styling the split header.

Without this, there is a 2px gap on the right of Split Header Right when Spotlight and List Navigation tools are not shown.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

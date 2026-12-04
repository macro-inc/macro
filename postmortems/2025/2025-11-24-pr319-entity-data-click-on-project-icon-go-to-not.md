---
pr: 319
title: "fix: entity data click on project icon go to not working"
date: 2025-11-24
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: backfilled
---

# fix: entity data click on project icon go to not working

[#319](https://github.com/macro-inc/macro/pull/319), merged 2025-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

SVGElement is not an instanceof html element but it is an instance of Element which has the closest api

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

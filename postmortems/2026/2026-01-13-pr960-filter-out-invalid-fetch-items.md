---
pr: 960
title: "fix: filter out invalid fetch items"
date: 2026-01-13
area: "repo"
crates: []
paths:
  - "js/app/packages/core/signal/preview.ts"
severity: user-facing
source: backfilled
---

# fix: filter out invalid fetch items

[#960](https://github.com/macro-inc/macro/pull/960), merged 2026-01-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

https://github.com/macro-inc/macro/blob/0ce4edc316b9e72f5f7415ae0cef56763ddaa6f6/js/app/packages/core/component/Properties/hooks/usePropertyEntityDisplay.tsx?plain=1#L71 
passes in empty id cuz its a hook, let's filter it out here

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

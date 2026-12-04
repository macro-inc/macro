---
pr: 1205
title: "fix(favicon): sync favicon across tabs"
date: 2026-01-28
area: "favicon"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/package.json"
  - "js/app/packages/app/component/ReactiveFavicon.tsx"
  - "js/app/packages/app/util/favicon.ts"
severity: user-facing
source: backfilled
---

# fix(favicon): sync favicon across tabs

[#1205](https://github.com/macro-inc/macro/pull/1205), merged 2026-01-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Create broadcast channel so that favicon updates on one tab are reflected across all tabs.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

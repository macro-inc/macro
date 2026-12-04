---
pr: 2942
title: "fix(mobile): mobile drawer not opening on android"
date: 2026-04-29
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileDrawer.tsx"
severity: user-facing
source: backfilled
---

# fix(mobile): mobile drawer not opening on android

[#2942](https://github.com/macro-inc/macro/pull/2942), merged 2026-04-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Virtual keyboard var is not set on android so that bottom position was invalid. This PR updates it to fallback to 0

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

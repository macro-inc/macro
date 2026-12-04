---
pr: 2042
title: "fix(permissions): don't use auth check to block view permissions"
date: 2026-03-19
area: "permissions"
crates: []
paths:
  - "js/app/packages/core/signal/permissions.ts"
severity: user-facing
source: backfilled
---

# fix(permissions): don't use auth check to block view permissions

[#2042](https://github.com/macro-inc/macro/pull/2042), merged 2026-03-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The view permissions check we where using for `SplitLabel` was conflating document permissions with authentication. A user who is !authenticated should have view access and split label should show correctly.


Before:


After:

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

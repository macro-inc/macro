---
pr: 5123
title: "fix(soup): read for notifications throwing error"
date: 2026-07-23
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/filters/predicates.ts"
severity: user-facing
source: backfilled
---

# fix(soup): read for notifications throwing error

[#5123](https://github.com/macro-inc/macro/pull/5123), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Caused by search using quick access entities which have notifications attached to them but are not functions like the soup. Ideally we'll move to the no function approach eventually for soup as well

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

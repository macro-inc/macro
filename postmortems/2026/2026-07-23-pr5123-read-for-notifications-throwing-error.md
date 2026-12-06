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
source: enriched
---

# fix(soup): read for notifications throwing error

[#5123](https://github.com/macro-inc/macro/pull/5123), merged 2026-07-23.

## Symptom

Notification filtering in search could throw when reading attached notifications.

## Root cause

The predicate called `attachedNotifications` as a function, but search's quick-access entities can supply an array.

## Fix

In `getPredicateNotifications`, call accessor values and return array values directly. Keep the existing fallback for other inputs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

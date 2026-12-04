---
pr: 2339
title: "fix(email): use fixed width for sender column in email list"
date: 2026-04-01
area: "email"
crates: []
paths:
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: backfilled
---

# fix(email): use fixed width for sender column in email list

[#2339](https://github.com/macro-inc/macro/pull/2339), merged 2026-04-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- The sender name column in the email list (next-soup view) used `clamp(6rem, 20%, 16rem)`, which caused sender names like "Datadog Alerts" and "Float Notifications" to truncate when the page narrowed.
- Changed to a fixed `12rem` width so the subject and snippet columns absorb the shrinkage first, keeping sender names readable.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

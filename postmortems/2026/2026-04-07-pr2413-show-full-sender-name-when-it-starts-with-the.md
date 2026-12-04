---
pr: 2413
title: "fix(email): show full sender name when it starts with \"The\""
date: 2026-04-07
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/util/name.ts"
severity: user-facing
source: backfilled
---

# fix(email): show full sender name when it starts with "The"

[#2413](https://github.com/macro-inc/macro/pull/2413), merged 2026-04-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fixes `getFirstName` in `block-email/util/name.ts` to return the full sender name when it starts with "The " (e.g. "The Vanta Team") instead of truncating to just "The"
- Other sender names continue to show first name only as before

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

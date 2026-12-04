---
pr: 3324
title: "fix(channel): restore call case in stringToItemType"
date: 2026-05-18
area: "channel"
crates: []
paths:
  - "js/app/packages/service-clients/service-storage/client.ts"
severity: user-facing
source: backfilled
---

# fix(channel): restore call case in stringToItemType

[#3324](https://github.com/macro-inc/macro/pull/3324), merged 2026-05-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

PR #3164 incidentally removed `case 'call':` from `stringToItemType`, which silently regressed the call-share fix from #3276 — call attachments fell through to `undefined`, got filtered out of the soup query, and rendered as deleted.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

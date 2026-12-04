---
pr: 2340
title: "fix(email): adjust sender column spacing in email list"
date: 2026-04-01
area: "email"
crates: []
paths:
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: backfilled
---

# fix(email): adjust sender column spacing in email list

[#2340](https://github.com/macro-inc/macro/pull/2340), merged 2026-04-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Reduces sender column width from 12rem to 10rem for tighter spacing between sender and subject
- Truncates sender name text at 8rem within the 10rem column, so long names like "The Google Workspace" truncate sooner while column alignment is preserved
- Follows up on #2339 which switched from percentage-based to fixed-width sender column

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

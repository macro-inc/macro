---
pr: 124
title: "fix: emails should show participant list, not user's own name"
date: 2025-11-13
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
  - "js/app/packages/macro-entity/src/queries/email.ts"
  - "js/app/packages/macro-entity/src/types/entity.ts"
severity: user-facing
source: backfilled
---

# fix: emails should show participant list, not user's own name

[#124](https://github.com/macro-inc/macro/pull/124), merged 2025-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Email name field in Soup now shows a list of participants first names. We use Macro names if they have one set, or Email names if not.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

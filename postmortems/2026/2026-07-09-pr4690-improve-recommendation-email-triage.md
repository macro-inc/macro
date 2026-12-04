---
pr: 4690
title: "fix(home): improve recommendation email triage"
date: 2026-07-09
area: "home"
crates: []
paths:
  - "js/app/packages/queries/ai/homeRecommendations.ts"
  - "js/app/packages/queries/ai/tests/homeRecommendations.test.ts"
severity: user-facing
source: backfilled
---

# fix(home): improve recommendation email triage

[#4690](https://github.com/macro-inc/macro/pull/4690), merged 2026-07-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Prioritizes direct-to-user emails and requires the recommendation agent to inspect the latest message before surfacing an email, filtering out threads that need no follow-up.

Macro task: cBSi2obpeTeEmwzAxJVzS

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/queries/ai/tests/homeRecommendations.test.ts`

## Prior art

_not recorded_

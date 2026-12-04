---
pr: 1212
title: "fix(ai): instructionsMd eager fetch blocking render"
date: 2026-01-27
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/constant/prompts.ts"
severity: user-facing
source: backfilled
---

# fix(ai): instructionsMd eager fetch blocking render

[#1212](https://github.com/macro-inc/macro/pull/1212), merged 2026-01-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Because the additionalContext hook was being called top level and returning a memo with eagerly evaluated the instructionsMd query. We where blocking first render on the fetch of the instructions md content.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

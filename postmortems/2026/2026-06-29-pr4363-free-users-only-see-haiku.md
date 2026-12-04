---
pr: 4363
title: "fix(chat): free users only see Haiku"
date: 2026-06-29
area: "chat"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/ChatInput.tsx"
severity: user-facing
source: backfilled
---

# fix(chat): free users only see Haiku

[#4363](https://github.com/macro-inc/macro/pull/4363), merged 2026-06-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Restricts the AI chat model selector to Haiku only for free-tier users (paid users still see all models), matching the backend entitlement gate. (macro-2091)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

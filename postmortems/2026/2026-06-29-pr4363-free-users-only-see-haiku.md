---
pr: 4363
title: "fix(chat): free users only see Haiku"
date: 2026-06-29
area: "chat"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/ChatInput.tsx"
severity: user-facing
source: enriched
---

# fix(chat): free users only see Haiku

[#4363](https://github.com/macro-inc/macro/pull/4363), merged 2026-06-29.

## Symptom

_not recorded_

## Root cause

`ChatInput` used separate visible model lists for paid and free plans.

## Fix

`ChatInput.tsx` lists every model and derives its availability from `modelsForPlan`. Locked premium entries route free users to the paywall.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

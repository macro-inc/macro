---
pr: 4779
title: "fix(paywall): wrong text shown for locked model interaction"
date: 2026-07-13
area: "paywall"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.tsx"
  - "apps/web/src/lib/core/constant/PaywallState.tsx"
severity: user-facing
source: enriched
---

# fix(paywall): wrong text shown for locked model interaction

[#4779](https://github.com/macro-inc/macro/pull/4779), merged 2026-07-13.

## Symptom

Selecting a locked AI model displayed daily usage-limit copy.

## Root cause

The model picker in `ChatInput.tsx` opened `PaywallKey.MODEL_LIMIT`, whose message described exhausting daily requests.

## Fix

Use `PaywallKey.O1_LIMIT` for the locked selection. Remove the unused `MODEL_LIMIT` key and copy from `PaywallState.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 4251
title: "fix(chat): persist selected model across new-chat redirect (macro-1940)"
date: 2026-06-22
area: "chat"
crates: []
paths:
  - "js/app/packages/block-chat/component/Chat.tsx"
  - "js/app/packages/core/component/AI/signal/pendingSend.ts"
severity: user-facing
source: backfilled
---

# fix(chat): persist selected model across new-chat redirect (macro-1940)

[#4251](https://github.com/macro-inc/macro/pull/4251), merged 2026-06-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Seeds the new chat's model selector from the soup chat input's pending send so the selected model persists across the new-chat redirect instead of resetting to the default.

Fixes macro-1940.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

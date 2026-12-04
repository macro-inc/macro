---
pr: 2352
title: "fix(ai): Fix unowned `createEffect` + fix remounting messages"
date: 2026-04-03
area: "ai"
crates: []
paths:
  - "js/app/packages/app/types.d.ts"
  - "js/app/packages/block-chat/component/Chat.tsx"
  - "js/app/packages/core/component/AI/component/message/AssistantMessage.tsx"
  - "js/app/packages/core/component/AI/state/createChatController.ts"
severity: user-facing
source: backfilled
---

# fix(ai): Fix unowned `createEffect` + fix remounting messages

[#2352](https://github.com/macro-inc/macro/pull/2352), merged 2026-04-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- fix crateEffect used outside of reactive context
- fix remounting messages

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 4801
title: "fix(ai): exclude current chat from open context"
date: 2026-07-14
area: "ai"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/input/buildRequest.ts"
  - "apps/web/src/lib/core/component/AI/constant/openEntitiesPrompt.test.ts"
  - "apps/web/src/lib/core/component/AI/constant/openEntitiesPrompt.ts"
  - "apps/web/src/lib/core/component/AI/constant/prompts.ts"
severity: user-facing
source: enriched
---

# fix(ai): exclude current chat from open context

[#4801](https://github.com/macro-inc/macro/pull/4801), merged 2026-07-14.

## Symptom

An AI chat could appear in its own open-entity prompt.

## Root cause

The open-entity prompt builder enumerated splits without knowing the receiving chat's ID.

## Fix

Pass `chatId` from `buildRequest.ts` into the prompt builder. In `openEntitiesPrompt.ts`, skip the matching chat while retaining the other open entities.

## How it was found

_not recorded_

## Prevention

Add `openEntitiesPrompt.test.ts` coverage for omitting the active chat and returning no open-entity prompt when it is the only open split.

## Prior art

None found.

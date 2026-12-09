---
pr: 1212
title: "fix(ai): instructionsMd eager fetch blocking render"
date: 2026-01-27
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/constant/prompts.ts"
severity: user-facing
source: enriched
---

# fix(ai): instructionsMd eager fetch blocking render

[#1212](https://github.com/macro-inc/macro/pull/1212), merged 2026-01-27.

## Symptom

The first render waited for the user's instructions Markdown to load.

## Root cause

`useAdditionalInstructions` returned a `createMemo` that evaluated the instructions query eagerly when the hook ran.

## Fix

`prompts.ts` returns a lazy function and reads query data only once `isSuccess` is true. Calling the hook no longer reads the instructions during the initial render.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

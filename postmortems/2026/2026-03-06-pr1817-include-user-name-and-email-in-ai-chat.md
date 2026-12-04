---
pr: 1817
title: "fix(chat): include user name and email in AI chat instructions"
date: 2026-03-06
area: "chat"
crates: []
paths:
  - "js/app/packages/core/component/AI/constant/prompts.ts"
severity: user-facing
source: enriched
---

# fix(chat): include user name and email in AI chat instructions

[#1817](https://github.com/macro-inc/macro/pull/1817), merged 2026-03-06.

## Symptom

AI chat could lack the user's name and email address in its system prompt.

## Root cause

`js/app/packages/core/component/AI/constant/prompts.ts` read the name from the legacy permissions response, which used a stale name column. It did not include the address.

## Fix

The prompt fetches first and last names with `authServiceClient.getUserName()`, the same source as Account settings. It includes the available name parts and the address from user context.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

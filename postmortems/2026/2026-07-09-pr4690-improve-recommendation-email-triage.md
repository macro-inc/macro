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
source: enriched
---

# fix(home): improve recommendation email triage

[#4690](https://github.com/macro-inc/macro/pull/4690), merged 2026-07-09.

## Symptom

Home recommendations could surface email threads that needed no follow-up.

## Root cause

The recommendation schema and prompt in `homeRecommendations.ts` allowed email candidates from the list without requiring inspection of the latest message body.

## Fix

The prompt prioritizes actionable mail sent directly to the user and requires fetching and reading the latest message. The output schema ties the suggested action, source, and reason to that message.

## How it was found

_not recorded_

## Prevention

`js/app/packages/queries/ai/tests/homeRecommendations.test.ts` checks that the prompt requires `GetThread` and the latest body and that the schema grounds email output in the inspected message.

## Prior art

None found.

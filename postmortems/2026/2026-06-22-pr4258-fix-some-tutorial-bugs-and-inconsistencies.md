---
pr: 4258
title: "fix(tutorial): fix some tutorial bugs and inconsistencies"
date: 2026-06-22
area: "tutorial"
crates: []
paths:
  - "js/app/packages/app/component/interactive-onboarding/components/MockAppChrome.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/command-k.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/create-entity.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/markdown-mentions.tsx"
  - "js/app/packages/app/component/interactive-onboarding/sandbox/sandbox-store.ts"
severity: user-facing
source: enriched
---

# fix(tutorial): fix some tutorial bugs and inconsistencies

[#4258](https://github.com/macro-inc/macro/pull/4258), merged 2026-06-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Remove the mock sidebar command button and its activation handling in `MockAppChrome.tsx`. Include snippets in the tutorial's Documents search category in `lessons/command-k.tsx` and update the sandbox lessons.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

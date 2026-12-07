---
pr: 5186
title: "fix: click out escapes the ai editing prompt"
date: 2026-07-25
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/DocumentAiEditBar.tsx"
severity: user-facing
source: enriched
---

# fix: click out escapes the ai editing prompt

[#5186](https://github.com/macro-inc/macro/pull/5186), merged 2026-07-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Move the `clickOutside` directive in `DocumentAiEditBar.tsx` from the outer element to the prompt container. The inner prompt now defines the click-outside boundary.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 7161
title: "fix(reviews): redirect disabled Reviews list to Tasks"
date: 2026-09-28
area: "reviews"
crates:
  - "web"
paths:
  - "apps/web/src/features/reviews-view/route.tsx"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: enriched
---

# fix(reviews): redirect disabled Reviews list to Tasks

[#7161](https://github.com/macro-inc/macro/pull/7161), merged 2026-09-28.

## Symptom

Opening the Reviews list directly could show it with the Reviews feature disabled.

## Root cause

In `features/reviews-view/route.tsx`, the list route did not gate rendering on the feature flag.

## Fix

Wait for the flag in the Reviews route and replace the list with the Tasks route when disabled. Preserve direct review detail links.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

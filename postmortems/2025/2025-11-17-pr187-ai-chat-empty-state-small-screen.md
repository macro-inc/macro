---
pr: 187
title: "fix (ai): chat empty state small screen"
date: 2025-11-17
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/AIChatEmptyState.tsx"
severity: user-facing
source: enriched
---

# fix (ai): chat empty state small screen

[#187](https://github.com/macro-inc/macro/pull/187), merged 2025-11-17.

## Symptom

The AI chat empty state did not fit narrow screens.

## Root cause

The empty-state grid in `js/app/packages/core/component/AI/component/AIChatEmptyState.tsx` sized both columns to their max-content widths.

## Fix

Change `AiChatEmptyState` to use `max-content` for the first column and `auto` for the second. This lets the second column shrink with the available width.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

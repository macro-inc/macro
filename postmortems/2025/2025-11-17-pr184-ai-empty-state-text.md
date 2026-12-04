---
pr: 184
title: "fix (ai): empty state text"
date: 2025-11-17
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/AIChatEmptyState.tsx"
severity: user-facing
source: enriched
---

# fix (ai): empty state text

[#184](https://github.com/macro-inc/macro/pull/184), merged 2025-11-17.

## Symptom

The AI chat empty state showed a misspelling of “questions” in its helper text.

## Root cause

The helper text in `AiChatEmptyState` in `js/app/packages/core/component/AI/component/AIChatEmptyState.tsx` contained the misspelling in its string literal.

## Fix

`AiChatEmptyState` replaces the helper text. The new copy describes searching files, emails, and channels.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 3158
title: "fix(mentions): rank users/groups first on mobile mention menu"
date: 2026-05-08
area: "mentions"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.test.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.ts"
severity: user-facing
source: backfilled
---

# fix(mentions): rank users/groups first on mobile mention menu

[#3158](https://github.com/macro-inc/macro/pull/3158), merged 2026-05-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On mobile, the @ menu collapsed every source into one freshness-sorted list, so people and groups got buried under recently-touched docs and channels. The mobile sort now ranks users/groups first (matching desktop's People & Groups bucket) before the freshness-interleaved remainder.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.test.ts`

## Prior art

_not recorded_

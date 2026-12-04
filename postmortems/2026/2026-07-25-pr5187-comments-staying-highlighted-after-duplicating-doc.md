---
pr: 5187
title: "fix: comments staying highlighted after duplicating doc"
date: 2026-07-25
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/CommentsProvider.tsx"
  - "apps/web/src/features/block-md/comments/commentsResource.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/comments/commentPlugin.ts"
severity: user-facing
source: backfilled
---

# fix: comments staying highlighted after duplicating doc

[#5187](https://github.com/macro-inc/macro/pull/5187), merged 2026-07-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

My stab at https://github.com/macro-inc/macro/pull/5158
Small change on frontend to remove orphaned highlights. I think it's much cleaner this way (and will generally be more robust)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

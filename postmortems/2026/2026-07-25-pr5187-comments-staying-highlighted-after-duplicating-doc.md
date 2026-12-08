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
source: enriched
---

# fix: comments staying highlighted after duplicating doc

[#5187](https://github.com/macro-inc/macro/pull/5187), merged 2026-07-25.

## Symptom

A duplicated Markdown document could retain highlights for comments that did not exist in the copy.

## Root cause

The editor retained comment marks whose anchor IDs were absent from the fetched comment threads.

## Fix

`CommentsProvider.tsx` collects valid anchor IDs once the fetch has completed successfully. It dispatches `REMOVE_ORPHANED_COMMENT_MARKS_COMMAND` so the editor can strip marks that have no matching thread.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5158](https://github.com/macro-inc/macro/pull/5158): Addressed orphaned comment highlights after document duplication.

---
pr: 7199
title: "fix(md): navigate to comment notifications on the first click"
date: 2026-09-29
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/MessageCommentsProvider.test.tsx"
  - "apps/web/src/features/block-md/comments/MessageCommentsProvider.tsx"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(md): navigate to comment notifications on the first click

[#7199](https://github.com/macro-inc/macro/pull/7199), merged 2026-09-29.

## Symptom

Opening an inline-comment notification while the Markdown editor loaded could leave the user at the top of the document until a second click.

## Root cause

`MessageCommentsProvider` handled the target when marks were published, before the editor's location and target DOM element were ready.

## Fix

`MessageCommentsProvider.tsx` waits for `locationReady` and for the target mark to attach before scrolling, highlighting the reply, and consuming navigation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-md/comments/MessageCommentsProvider.test.tsx` covers both editor/data load orders, detached marks, and repeat navigation.

## Prior art

None found.

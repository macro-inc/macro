---
pr: 6703
title: "fix(web): render document comments without block context"
date: 2026-09-21
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/CommentMargin.tsx"
  - "apps/web/src/features/block-pdf/component/RightMarginLayout.tsx"
  - "apps/web/src/lib/core/comments/Comment.tsx"
  - "apps/web/src/lib/core/comments/Thread.test.tsx"
  - "apps/web/src/lib/core/comments/Thread.tsx"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(web): render document comments without block context

[#6703](https://github.com/macro-inc/macro/pull/6703), merged 2026-09-21.

## Symptom

Expanding an anchored document comment in Drive's detail pane could replace the document with a missing Block context error.

## Root cause

`Thread.tsx` called a block identity hook, although Drive detail renders without that provider.

## Fix

Markdown and PDF surfaces pass the document type through comments context. Thread rendering and comment actions use that context instead of requiring a surrounding block.

## How it was found

The issue was reproduced in development by opening a document in Drive and expanding an anchored comment.

## Prevention

No new regression test added.

## Prior art

- [#6443](https://github.com/macro-inc/macro/pull/6443): introduced the unguarded block reads.
- [#6513](https://github.com/macro-inc/macro/pull/6513): added the document detail surface without block context.

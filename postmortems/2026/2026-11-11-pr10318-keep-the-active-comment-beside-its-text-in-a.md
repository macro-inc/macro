---
pr: 10318
title: "fix(comments): keep the active comment beside its text in a crowded margin"
date: 2026-11-11
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/commentLayout.test.tsx"
  - "apps/web/src/features/block-md/comments/commentLayout.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(comments): keep the active comment beside its text in a crowded margin

[#10318](https://github.com/macro-inc/macro/pull/10318), merged 2026-11-11.

## Symptom

In a crowded Markdown margin, selecting a comment could leave its card far from its highlight.

## Root cause

The final floor pass in `stackMarginThreads` pushed the selected card with the entire stack. The layout also read the active mark with `untrack`.

## Fix

Keep the active card anchored within page bounds and place the other cards around it in `commentLayout.ts`. Track the selected mark so a selection triggers layout directly.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/block-md/comments/commentLayout.test.tsx`.

## Prior art

- [#8459](https://github.com/macro-inc/macro/pull/8459): introduced the floor pass that moved the selected card.

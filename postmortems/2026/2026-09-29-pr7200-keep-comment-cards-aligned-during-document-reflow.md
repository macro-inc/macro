---
pr: 7200
title: "fix(md): keep comment cards aligned during document reflow"
date: 2026-09-29
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/commentLayout.test.tsx"
  - "apps/web/src/features/block-md/comments/commentLayout.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(md): keep comment cards aligned during document reflow

[#7200](https://github.com/macro-inc/macro/pull/7200), merged 2026-09-29.

## Symptom

Comment cards could briefly move away from their highlights when content above the viewport resized.

## Root cause

`createCommentLayout` throttled geometry reads triggered by resize and layout shifts, so the browser could paint cards with stale offsets after scroll anchoring.

## Fix

Measure the mark positions immediately on margin and editor resizes and internal layout shifts. Keep ordinary editor updates throttled.

## How it was found

A recording and controlled WebKit reflow showed the misalignment.

## Prevention

Added consecutive layout-change regressions in `block-md/comments/commentLayout.test.tsx`.

## Prior art

None found.

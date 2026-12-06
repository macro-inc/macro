---
pr: 3652
title: "fix(md): un-brick vertical margin changes for empty states"
date: 2026-05-29
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/theme.ts"
severity: user-facing
source: enriched
---

# fix(md): un-brick vertical margin changes for empty states

[#3652](https://github.com/macro-inc/macro/pull/3652), merged 2026-05-29.

## Symptom

Markdown empty states had excess vertical spacing at the edges.

## Root cause

`js/app/packages/core/component/LexicalMarkdown/theme.ts` applied the same `VERTICAL_GAP` margin to interior nodes and the first and last nodes.

## Fix

`VERTICAL_GAP` keeps its base spacing and adds smaller first-node top and last-node bottom margins. The overrides reduce the spacing at the outer edges.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

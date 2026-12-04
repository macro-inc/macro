---
pr: 428
title: "fix(soup): hide tables in soup message snippets"
date: 2025-12-02
area: "soup"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/theme.ts"
severity: user-facing
source: enriched
---

# fix(soup): hide tables in soup message snippets

[#428](https://github.com/macro-inc/macro/pull/428), merged 2025-12-02.

## Symptom

Markdown tables appeared in unified-list message snippets.

## Root cause

The `Table` renderer in `StaticMarkdown.tsx` applied hardcoded container classes, so the snippet theme could not hide the wrapper.

## Fix

Read the table wrapper class from the static Markdown theme and hide the wrapper while content is generating. In `LexicalMarkdown/theme.ts`, hide the wrapper and table for unified-list snippets.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

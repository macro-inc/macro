---
pr: 4016
title: "fix(md): md text area misalgned placeholder"
date: 2026-06-12
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
severity: user-facing
source: enriched
---

# fix(md): md text area misalgned placeholder

[#4016](https://github.com/macro-inc/macro/pull/4016), merged 2026-06-12.

## Symptom

The placeholder in an empty Markdown textarea was vertically misaligned.

## Root cause

The placeholder paragraph in `MarkdownTextarea.tsx` had no vertical margin class.

## Fix

Add `my-1.5` to the placeholder paragraph in `js/app/packages/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx`. This adjusts its vertical spacing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

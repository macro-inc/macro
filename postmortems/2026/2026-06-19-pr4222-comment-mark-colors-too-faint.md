---
pr: 4222
title: "fix(md): comment mark colors too faint"
date: 2026-06-19
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/styles.css"
severity: user-facing
source: enriched
---

# fix(md): comment mark colors too faint

[#4222](https://github.com/macro-inc/macro/pull/4222), merged 2026-06-19.

## Symptom

Markdown comment marks were too faint.

## Root cause

The comment mark rules in `LexicalMarkdown/styles.css` derived translucent backgrounds from `--color-comment-bg`.

## Fix

Use `--color-comment` as the source color in each comment mark state. Keep the existing opacity levels.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 4145
title: "fix(md): editor not editable in skeleton state"
date: 2026-06-16
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
severity: user-facing
source: enriched
---

# fix(md): editor not editable in skeleton state

[#4145](https://github.com/macro-inc/macro/pull/4145), merged 2026-06-16.

## Symptom

The Markdown editor could accept changes before it finished loading and was still showing its skeleton.

## Root cause

The editability effects in `MarkdownEditor.tsx` used edit or comment permissions without requiring `editorReady()`.

## Fix

Gate both editability assignments on `editorReady()`. Apply the same readiness check to the related editor setup path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

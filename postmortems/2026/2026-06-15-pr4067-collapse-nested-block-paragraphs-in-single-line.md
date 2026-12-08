---
pr: 4067
title: "fix(lexical): collapse nested block paragraphs in single-line editors"
date: 2026-06-15
area: "lexical"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/single-line/singleLinePlugin.ts"
severity: user-facing
source: enriched
---

# fix(lexical): collapse nested block paragraphs in single-line editors

[#4067](https://github.com/macro-inc/macro/pull/4067), merged 2026-06-15.

## Symptom

Inserting snippets could add a second row to the single-line Soup search field. Long values could push the title and navigation controls off-screen.

## Root cause

The single-line plugin checked root children but missed paragraphs nested inside the root paragraph. The search wrapper could size itself from its content.

## Fix

Add a nested paragraph transform in `singleLinePlugin.ts` to unwrap inserted content. Give the wrapper in `soup-view.tsx` a zero minimum width and inline-size containment.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

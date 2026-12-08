---
pr: 753
title: "fix: lexical crash under suspense pt2"
date: 2025-12-23
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/component/TitleEditor.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/debug/EditorTestPage.tsx"
  - "js/app/packages/core/orchestrator.tsx"
severity: user-facing
source: enriched
---

# fix: lexical crash under suspense pt2

[#753](https://github.com/macro-inc/macro/pull/753), merged 2025-12-23.

## Symptom

The Markdown title editor could crash when rendered under Suspense.

## Root cause

`TitleEditor.tsx` attached the Lexical root and blur listener in `onMount`, which did not ensure the editor element was connected to the DOM.

## Fix

`TitleEditor` waits for `onElementConnect` before attaching the editor root and registering the blur listener and cleanup. `createBlockElement` in `orchestrator.tsx` now renders the block through Solid's `Dynamic`.

## How it was found

_not recorded_

## Prevention

`EditorTestPage.tsx` retains the delayed editor under Suspense and moves that manual test case nearer the top of the page.

## Prior art

- [#742](https://github.com/macro-inc/macro/pull/742): Earlier fix for Markdown editor behavior under Suspense.

---
pr: 896
title: "fix(md): wrap mention menu history query in suspense"
date: 2026-01-09
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu.tsx"
  - "js/app/packages/queries/history/history.ts"
severity: user-facing
source: enriched
---

# fix(md): wrap mention menu history query in suspense

[#896](https://github.com/macro-inc/macro/pull/896), merged 2026-01-09.

## Symptom

_not recorded_

## Root cause

`MentionsMenu.tsx` read history without a menu-local Suspense boundary, and `useHistoryQuery` did not provide previous data as a placeholder.

## Fix

Render `MentionsMenuInner` inside a Suspense boundary and mount its options through `Dynamic`. Keep the previous result as placeholder data in `queries/history/history.ts` while a new query loads.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 2622
title: "fix(tasks): allow go to location for task snippets"
date: 2026-04-16
area: "tasks"
crates: []
paths:
  - "js/app/packages/core/component/DocumentPreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/BlockLink.tsx"
severity: user-facing
source: enriched
---

# fix(tasks): allow go to location for task snippets

[#2622](https://github.com/macro-inc/macro/pull/2622), merged 2026-04-16.

## Symptom

Task snippets did not offer Go to Location.

## Root cause

`PopupPreview` in `DocumentPreview.tsx` only handled location jumps for channels, and the block allowlist did not include tasks.

## Fix

`BlockLink.tsx` adds `task` to the location-capable types and exports the type guard. `PopupPreview` uses the guard and passes the actual block type to navigation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 12686
title: "fix(search): keep the cursor, pills and semicolons in the Search field"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-field.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownConfigBuilder.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): keep the cursor, pills and semicolons in the Search field

[#12686](https://github.com/macro-inc/macro/pull/12686), merged 2026-12-01.

## Symptom

Clearing the Search field could leave focus outside it. Back could replace mention pills with plain text, and typing a semicolon could open the snippet menu.

## Root cause

The clear control handled mouse-down without restoring root focus, split history saved only plain text, and the editor still enabled the snippet trigger.

## Fix

`soup-view-search-bar.tsx` carries the field markup with its matching query and resets it when an external query replaces it. The Search field clears on an accessible click and focuses its root. `MarkdownConfigBuilder.ts` lets it omit the snippet trigger.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-field.test.tsx` updates the Search field interaction coverage.

## Prior art

None found.

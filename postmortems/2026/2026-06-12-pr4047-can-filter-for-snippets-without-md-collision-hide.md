---
pr: 4047
title: "fix(soup): can filter for snippets without md collision, hide snippet team sharing"
date: 2026-06-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/configs/document.ts"
  - "js/app/packages/app/component/next-soup/filters/filter-store/field-values.ts"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "js/app/packages/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
severity: user-facing
source: enriched
---

# fix(soup): can filter for snippets without md collision, hide snippet team sharing

[#4047](https://github.com/macro-inc/macro/pull/4047), merged 2026-06-12.

## Symptom

The markdown file filter also matched snippets, and snippets could not be selected as a distinct type.

## Root cause

In `filters/configs/document.ts`, the markdown predicate used file type alone, while snippets are stored as markdown with a subtype.

## Fix

Exclude subtypes from the plain markdown predicate and add `doc-snippet` with a subtype check. Expose the new option in `unified-filter-dropdown.tsx` and restrict the affected markdown side-panel section to owners.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

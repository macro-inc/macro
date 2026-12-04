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
source: backfilled
---

# fix(search): keep the cursor, pills and semicolons in the Search field

[#12686](https://github.com/macro-inc/macro/pull/12686), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Three small fixes to the Search field: the desktop Search view, find in a channel, and the command menu's Search for.

- **The x leaves the cursor in the field.** It cleared on mousedown, which prevents the default to keep focus where it was. So after Escape, or after opening a result, focus stayed on the page and the next keys went to global shortcuts. From the keyboard it did nothing. It now clears on click, by mouse or keyboard, and focuses the field. Lexical's own `focus()` only moves the selection, which an emptied field doesn't have, so the field's root element takes focus.
- **Back keeps @mention pills.** The Search view kept only the plain query in its split entry, so going Back rebuilt the field from text and a pill came back as its address. The view now also keeps the field's markup in the entry (`search.markdown`, through the new `initialMarkdown` and `onMarkdownChange` props). The field opens with that markup while it still reads as the kept query, and otherwise with the plain query as before. A write from outside the field (the command menu's handoff, a host's own change) replaces the kept markup too.
- **`;` types a semicolon.** Mentions bring the snippets menu unless the editor config opts out, and a picked snippet put Markdown into the query. The editor config builder gains `withoutSnippets()` for the existing `snippets: false` option, and only this field uses it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-field.test.tsx`

## Prior art

_not recorded_

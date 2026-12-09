---
pr: 1723
title: "fix: front end optimize search response handling"
date: 2026-02-27
area: "repo"
crates: []
paths:
  - "js/app/packages/core/util/searchHighlight.tsx"
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: enriched
---

# fix: front end optimize search response handling

[#1723](https://github.com/macro-inc/macro/pull/1723), merged 2026-02-27.

## Symptom

Search response rendering did extra work for both narrow and wide entity rows and for highlighted email snippets.

## Root cause

`ListEntity.tsx` prepared both layouts together and used `StaticMarkdown` for snippets whose highlighting was represented by `<macro_em>` tags.

## Fix

`ListEntity.tsx` observes row width and renders the matching layout. `searchHighlight.tsx` adds `HighlightRender` to style matched text directly from the highlight tags.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

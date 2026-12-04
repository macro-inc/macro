---
pr: 3206
title: "fix(soup): drop mention AND filter from soup search bar"
date: 2026-05-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): drop mention AND filter from soup search bar

[#3206](https://github.com/macro-inc/macro/pull/3206), merged 2026-05-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In the soup search bar, an `@sean` pill produced both `searchText="user@example.com"` (via `markdownToPlainText` on the editor) and `searchMentions=["macro|user@example.com"]` (via the editor's onCreate). The mention array got merged into `channel_filters.mentions` and AND'd with the text query, which excluded any message where the same text was present via plain text or an `<m-link>` — surprising for a search-bar `@` shortcut. The text path alone is strictly broader (the indexed `content` already renders user mentions as their email), so the AND only subtracted. Drop the merge and remove the now-dead `searchMentions` plumbing through the soup view context. Surfaces that pass `channel_filters.mentions` outside the search bar are unaffected.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

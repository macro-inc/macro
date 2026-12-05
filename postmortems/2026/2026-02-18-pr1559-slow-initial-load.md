---
pr: 1559
title: "fix(soup): slow initial load"
date: 2026-02-18
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/settings/SettingsWrapper.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu.tsx"
severity: user-facing
source: enriched
---

# fix(soup): slow initial load

[#1559](https://github.com/macro-inc/macro/pull/1559), merged 2026-02-18.

## Symptom

The unified list was slow to appear while the AI composer loaded history.

## Root cause

`soup-view.tsx` mounted the composer without a local Suspense boundary, and closed mentions and settings panels could initialize unused queries.

## Fix

Put a Suspense boundary around `SoupChatInput`. Mount the mentions menu and settings panel only when open, and reduce the search result limit from 100 to 50 in `create-search-state.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 7198
title: "fix(mentions): stabilize people and document results while typing"
date: 2026-09-29
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenuController.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenuController.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/entity-search.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/entity-search.ts"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(mentions): stabilize people and document results while typing

[#7198](https://github.com/macro-inc/macro/pull/7198), merged 2026-09-29.

## Symptom

Typing in mentions reset or reordered cached rows and could hide visible document matches. Discussion lost interaction-based people ranking.

## Root cause

The mentions UI rendered recomputed collections without stable row keys and capped previews at a hard limit.

## Fix

Retain matching cached rows in order and key categories and items by ID. Preserve people interaction ranking and distribute preview slots across matching categories.

## How it was found

_not recorded_

## Prevention

Update the mentions menu, controller, and user hook tests plus `apps/web/src/lib/core/context/quickAccess/entity-search.test.ts` and `projected-list.test.ts` for stable results.

## Prior art

- [#6923](https://github.com/macro-inc/macro/pull/6923): It addressed cache refreshes displacing local entity search results.

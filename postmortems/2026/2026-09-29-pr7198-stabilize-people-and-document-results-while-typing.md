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
source: backfilled
---

# fix(mentions): stabilize people and document results while typing

[#7198](https://github.com/macro-inc/macro/pull/7198), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Typing in the mentions menu cleared or re-ranked cached matches and rebuilt unchanged rows, while changing total match counts could hide visible documents; Discussion also discarded the interaction history used to rank people in document bodies. Preserve matching cached rows in cache order using compatible matching rules, key rendered categories and items by ID, retain shared-person interaction ranking, and keep three People preview rows while sharing remaining slots evenly across matching categories. Validated with 113 focused tests, regressions that fail against the preceding implementations, frontend TypeScript and `just check`; the preview budget remains a soft target so every matching category stays reachable.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenuController.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts`
- `apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts`
- `apps/web/src/lib/core/context/quickAccess/entity-search.test.ts`
- `apps/web/src/lib/core/context/quickAccess/projected-list.test.ts`

## Prior art

_not recorded_

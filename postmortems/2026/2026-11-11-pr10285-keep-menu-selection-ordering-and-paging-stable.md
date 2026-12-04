---
pr: 10285
title: "fix(quick-access): keep menu selection, ordering and paging stable while results arrive"
date: 2026-11-11
area: "quick-access"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/queries/entity-search.ts"
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.provider.test.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.test.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.ts"
  - "apps/web/src/lib/core/user/contact-filter-options.test.tsx"
  - "apps/web/src/lib/core/util/freshSort.ts"
  - "apps/web/src/lib/core/util/ordered-window.test.ts"
  - "apps/web/src/lib/core/util/ordered-window.ts"
  - "apps/web/src/lib/core/util/selection-anchor.test.ts"
  - "apps/web/src/lib/core/util/selection-anchor.ts"
  - "apps/web/src/lib/queries/contacts/alias-window.test.tsx"
  - "apps/web/src/lib/queries/contacts/alias-window.ts"
  - "apps/web/src/lib/queries/contacts/directory-query.ts"
  - "apps/web/src/lib/queries/contacts/directory-window-lifecycle.test.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(quick-access): keep menu selection, ordering and paging stable while results arrive

[#10285](https://github.com/macro-inc/macro/pull/10285), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

Name search in the command menu, the mentions menu, mobile name search, and the people pickers shares one person window. Several behaviours made the list move under the person using it:

- The person window dropped its page while the next read was pending (after each keystroke, on every contact cache change, and when a page was requested), and menus waited a second 200 ms debounce before reading. People landed after every other source, so the row under the highlight changed shortly after typing stopped; in the mentions menu Enter in that gap inserted a different row or nothing.
- Menus reset to their first row whenever the people window key changed. The key carried a refresh counter and the contact rows' ids, so it changed on refreshes and late answers, not only on a new page.
- Selection was positional, so results merging above the highlighted row changed what Enter did.
- Asking for more people replaced the listed page and jumped to the top.
- Ranking: rows with the typed letters scattered across them could outrank rows containing the typed word; people rows were re-slotted in window order across all positions, so a recent weak match took the slot an exact name earned; a person could sit below an equally matched channel or document.

## Fix

- **Window keys** name the page or growing list on screen, never a refresh of it.
- **Selection**: the command and mentions menus hold the row the user moved to by identity for the current query and view (`createSelectionAnchor`), and follow it when the list changes. An untouched default highlight stays positional. The mentions menu starts from the top for a new term.
- **People stay listed**: the person list keeps its still-matching rows for the same account and cache host while the next read is pending, and menu lists read without a second debounce. Contact alias resolution keeps the users it found for emails still listed while it resolves again.
- **Paging**: in menus, further pages of people and of contact matches are listed below the earlier ones, up to a bound. Property pickers keep their replaceable window with explicit paging.
- **Ranking in the command menu**: match quality first; rows that only match as scattered letters rank below rows containing the typed words; among equally good matches Macro users and DMs come before other rows; people keep window order only among equally good name matches. The slot helper no longer writes an empty row when an identity repeats.
- Tests cover each change at the unit level (window keys, the selection anchor, retained rows, appended pages, alias retention, ranking); the web guide and navigation walkthrough describe the rules.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/rank-command-search-items.test.ts`
- `apps/web/src/lib/core/context/quickAccess/person-list.provider.test.tsx`
- `apps/web/src/lib/core/context/quickAccess/person-list.test.tsx`
- `apps/web/src/lib/core/user/contact-filter-options.test.tsx`
- `apps/web/src/lib/core/util/ordered-window.test.ts`
- `apps/web/src/lib/core/util/selection-anchor.test.ts`
- `apps/web/src/lib/queries/contacts/alias-window.test.tsx`
- `apps/web/src/lib/queries/contacts/directory-window-lifecycle.test.tsx`

## Prior art

_not recorded_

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
source: enriched
---

# fix(quick-access): keep menu selection, ordering and paging stable while results arrive

[#10285](https://github.com/macro-inc/macro/pull/10285), merged 2026-11-11.

## Symptom

Quick Access searches could move the highlighted target under the user, replace earlier people on paging and rank weaker name matches above exact ones.

## Root cause

People reads dropped the current window while pending, and refresh-sensitive window keys caused selection resets. Selection used row position and broad source ordering could displace better matches.

## Fix

Keep matching people visible during refresh, append more results in menu lists and use stable window identities. Anchor deliberate selection by entity identity and preserve match quality before applying source preferences.

## How it was found

_not recorded_

## Prevention

Add coverage in `selection-anchor.test.ts`, `ordered-window.test.ts`, the Quick Access person-list tests and `rank-command-search-items.test.ts`.

## Prior art

- [#9111](https://github.com/macro-inc/macro/pull/9111): Earlier exact and prefix match ranking fix for Command-K.

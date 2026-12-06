---
pr: 9111
title: "fix(command): rank exact and prefix name matches first in Cmd+K"
date: 2026-10-29
area: "command"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mention-ranking.ts"
  - "apps/web/src/lib/core/util/freshSort.test.ts"
  - "apps/web/src/lib/core/util/freshSort.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(command): rank exact and prefix name matches first in Cmd+K

[#9111](https://github.com/macro-inc/macro/pull/9111), merged 2026-10-29.

## Symptom

Typing a project's full name into Command-K could rank it below recently viewed partial matches.

## Root cause

The default fuzzy settings gave matches the same score, leaving recency to order them. Numeric boosts alone could also let channels outrank exact project names.

## Fix

Add shared `NAME_MATCH_RANKING` in `freshSort.ts` with exact, prefix, and other groups. Use it in command and mention search and preserve ranking within each group.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/util/freshSort.test.ts` and `features/command/rank-command-search-items.test.ts` cover name match groups and command ordering.

## Prior art

- [#9069](https://github.com/macro-inc/macro/pull/9069): It added exact and prefix boosts in the mention menu.

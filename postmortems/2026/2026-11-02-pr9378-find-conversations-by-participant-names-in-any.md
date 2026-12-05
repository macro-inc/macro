---
pr: 9378
title: "fix(search): find conversations by participant names in any order"
date: 2026-11-02
area: "search"
crates:
  - "cache-core"
  - "client"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/lib/core/context/quickAccess/entity-search.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/entity-search.ts"
  - "apps/web/src/lib/core/util/freshSort.test.ts"
  - "apps/web/src/lib/core/util/freshSort.ts"
  - "apps/web/src/lib/core/util/string.ts"
  - "crates/client/cache-core/AGENTS.md"
  - "crates/client/cache-core/src/search.rs"
  - "crates/client/cache-core/src/search/test.rs"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): find conversations by participant names in any order

[#9378](https://github.com/macro-inc/macro/pull/9378), merged 2026-11-02.

## Symptom

Typing group participants in a different order could hide the conversation from Command-K and mobile name search.

## Root cause

The cache tokenizer treated commas as term text, and the Quick Access and command fuzzy matcher required the typed term order.

## Fix

Use `commaSeparatedChannelMatch` to allow unordered participant terms and rank matching groups near exact results. Treat a person's first word as exact for a matching DM or person name in command and mobile search.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/lib/core/context/quickAccess/entity-search.test.ts`, `util/freshSort.test.ts`, and `features/command/rank-command-search-items.test.ts` for unordered matches and ranking.

## Prior art

- [#9111](https://github.com/macro-inc/macro/pull/9111): It introduced the exact and prefix ranking groups extended here.

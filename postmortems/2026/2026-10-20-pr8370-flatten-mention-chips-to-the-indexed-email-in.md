---
pr: 8370
title: "fix(search): flatten mention chips to the indexed email in search queries"
date: 2026-10-20
area: "search"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "packages/lexical-core/tests/mentions.test.ts"
  - "packages/lexical-core/utils/parsers.ts"
severity: user-facing
source: enriched
---

# fix(search): flatten mention chips to the indexed email in search queries

[#8370](https://github.com/macro-inc/macro/pull/8370), merged 2026-10-20.

## Symptom

Searching for a user mention chip could miss messages containing that mention.

## Root cause

`SoupSearchbar` flattened the chip to the display name, while the channel index stored the address.

## Fix

`soup-view-search-bar.tsx` uses `markdownToSearchText` from `packages/lexical-core/utils/parsers.ts`. It flattens user chips to match the indexed text while preserving ordinary text.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/mentions.test.ts` covers search-specific mention parsing and plain text.

## Prior art

- [#5624](https://github.com/macro-inc/macro/pull/5624): Change identified in the PR body as introducing the formatter mismatch.

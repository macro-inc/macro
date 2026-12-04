---
pr: 10704
title: "fix(search): rank Cmd+K commands by what they act on"
date: 2026-11-13
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
severity: user-facing
source: enriched
---

# fix(search): rank Cmd+K commands by what they act on

[#10704](https://github.com/macro-inc/macro/pull/10704), merged 2026-11-13.

## Symptom

Searching Cmd+K for settings, mail, or calendar could bury the corresponding navigation command under unrelated names.

## Root cause

`rank-command-search-items.ts` scored the destination inside a verb-first label as a contains match.

## Fix

The ranker promotes a command whose final words exactly match the query above prefix matches and recognizes later-word prefixes. Exact entity names still rank first.

## How it was found

Development results showed navigation commands below multiple unrelated matches or outside the first screen.

## Prevention

`apps/web/src/features/command/rank-command-search-items.test.ts` adds cases for exact destination and later-word prefix ranking.

## Prior art

- [#9111](https://github.com/macro-inc/macro/pull/9111): Earlier exact-name and prefix ranking policy for Cmd+K.

---
pr: 11300
title: "fix(command): find commands typed in non-Latin scripts in Cmd+K"
date: 2026-11-18
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/lib/core/util/freshSort.ts"
  - "apps/web/src/lib/core/util/fuzzy.test.ts"
  - "apps/web/src/lib/core/util/fuzzy.ts"
severity: user-facing
source: enriched
---

# fix(command): find commands typed in non-Latin scripts in Cmd+K

[#11300](https://github.com/macro-inc/macro/pull/11300), merged 2026-11-18.

## Symptom

Cmd+K could return no commands for names typed in non-Latin scripts and lose multiword matches in other result lists.

## Root cause

`rank-command-search-items.ts` and `freshSort.ts` used uFuzzy defaults that split terms on characters outside the Latin alphabet.

## Fix

Both matchers use `ANY_SCRIPT_FUZZY_OPTIONS` from `fuzzy.ts`. The options retain combining marks and match contractions without ASCII-only word boundaries.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/command/rank-command-search-items.test.ts` and `apps/web/src/lib/core/util/fuzzy.test.ts` cover Unicode matching.

## Prior art

None found.

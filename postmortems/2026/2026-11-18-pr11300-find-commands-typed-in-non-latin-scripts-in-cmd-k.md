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
source: backfilled
---

# fix(command): find commands typed in non-Latin scripts in Cmd+K

[#11300](https://github.com/macro-inc/macro/pull/11300), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Cmd+K filtered commands with uFuzzy's default options, which split a query into terms on anything but Latin letters, so a command typed by its Japanese, Chinese, Korean, Russian, Hindi or Thai name matched nothing; multi-word queries in those scripts also lost commands and documents in `freshSort`'s eligibility filter, which was built the same way. Both matchers now use uFuzzy's Unicode options, with combining marks kept inside words for Devanagari and Thai and a contraction rule that no longer cuts elided words such as "d'équipe" (the Unicode `\b` only sees ASCII letters); ASCII queries split and match exactly as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/rank-command-search-items.test.ts`
- `apps/web/src/lib/core/util/fuzzy.test.ts`

## Prior art

_not recorded_

---
pr: 13399
title: "fix(command): rank a command named by a partly typed last word above names starting with it"
date: 2026-12-03
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/features/command/useCommandItems.ts"
severity: user-facing
source: backfilled
---

# fix(command): rank a command named by a partly typed last word above names starting with it

[#13399](https://github.com/macro-inc/macro/pull/13399), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Typing the start of what a command acts on (`sett` or `setting` for Go to Settings) tied the command with every name starting with the query, so recently viewed tasks listed above it. A query longer than three characters that reaches into a command label's last word now ranks the command as the whole word does: under exact names, above names that only start with it. Queries of up to three characters, where the menu already lists its best commands first, keep today's order, and the two now share one length.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/rank-command-search-items.test.ts`

## Prior art

_not recorded_

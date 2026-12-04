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
source: enriched
---

# fix(command): rank a command named by a partly typed last word above names starting with it

[#13399](https://github.com/macro-inc/macro/pull/13399), merged 2026-12-03.

## Symptom

Typing a partial final word such as `sett` in Cmd+K could rank recently viewed tasks above Go to Settings.

## Root cause

The command ranker elevated whole trailing words but gave a partial last-word match the same rank as an ordinary name prefix.

## Fix

Give longer partial queries that reach a command's last word the trailing-word rank in `rank-command-search-items.ts`. Share `SHORT_QUERY_LENGTH` with `useCommandItems.ts` to preserve the ordering for queries of up to three characters.

## How it was found

_not recorded_

## Prevention

`rank-command-search-items.test.ts` covers partial last-word ranking and preserves precedence for exact names.

## Prior art

None found.

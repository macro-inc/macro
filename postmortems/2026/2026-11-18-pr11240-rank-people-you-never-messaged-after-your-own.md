---
pr: 11240
title: "fix(command): rank people you never messaged after your own results in Cmd+K"
date: 2026-11-18
area: "command"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/lib/core/util/name-match-score.ts"
  - "apps/web/src/lib/core/util/recipient-match-rank.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(command): rank people you never messaged after your own results in Cmd+K

[#11240](https://github.com/macro-inc/macro/pull/11240), merged 2026-11-18.

## Symptom

Cmd+K could rank people the viewer had never messaged above their own matching projects, channels, documents, and agents.

## Root cause

The name ranking in `rankCommandSearchItems` treated exact and prefix contact matches like owned results and used a tie-breaker that promoted people.

## Fix

The ranker puts word-matching owned entries and known people first, then word-matching strangers, then weaker matches. Team membership or DM activity identifies a known person.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/command/rank-command-search-items.test.ts` updates contact and entity ranking coverage.

## Prior art

- [#9111](https://github.com/macro-inc/macro/pull/9111): Introduced ranking for exact and prefix names.

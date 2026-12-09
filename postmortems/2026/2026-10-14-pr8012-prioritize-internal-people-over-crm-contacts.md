---
pr: 8012
title: "fix(command): prioritize internal people over CRM contacts"
date: 2026-10-14
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/features/command/useCommandItems.contacts.test.ts"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(command): prioritize internal people over CRM contacts

[#8012](https://github.com/macro-inc/macro/pull/8012), merged 2026-10-14.

## Symptom

A recent CRM contact could rank higher than a teammate or an older internal DM in Command-K People and All.

## Root cause

The freshness score could outweigh the existing DM boost, and user rows had no equivalent boost.

## Fix

In `rank-command-search-items.ts`, reorder the people slots after retaining cache and server matches. Keep DMs and users ahead of CRM contacts while preserving order within each group.

## How it was found

A browser check reproduced CRM contacts appearing ahead of internal DMs.

## Prevention

`apps/web/src/features/command/rank-command-search-items.test.ts` and `useCommandItems.contacts.test.ts` cover old DMs, users without activity, and late contact results.

## Prior art

- [#7086](https://github.com/macro-inc/macro/pull/7086): It stabilized cache hydration and ranking in the same command search path.

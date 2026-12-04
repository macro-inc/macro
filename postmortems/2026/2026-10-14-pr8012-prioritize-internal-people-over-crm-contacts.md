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
source: backfilled
---

# fix(command): prioritize internal people over CRM contacts

[#8012](https://github.com/macro-inc/macro/pull/8012), merged 2026-10-14.

## Symptom

A recent CRM contact could rank ahead of an internal DM once the DM's viewed-at timestamp aged past FreshSort's 30-day recency window. The existing 1.8× DM boost did not guarantee People priority, and Macro user rows had no equivalent boost.

## Root cause

_not recorded_

## Fix

Keep matching DMs and Macro users ahead of CRM contacts in Command-K People and All. Apply the priority after retaining cache/server matches, preserve the existing ranking within both People groups, and leave other result types in their original positions. Empty-query recency lists are unchanged.

## How it was found

_not recorded_

## Prevention

- 82 tests passed across Command-K, FreshSort, and contact helpers, including regressions for old DMs, users without activity, preserved matches, and late server contacts.
- Frontend TypeScript and `just check` passed.
- Browser-verified the exact preview: searching `eric` puts the three internal DMs before CRM contacts in both People and All; Arrow Down selects the next teammate. The existing dev build reproduced contacts ahead of those DMs.
- Updated the command-menu browser guide with the ordering and verification cases.

## Prior art

_not recorded_

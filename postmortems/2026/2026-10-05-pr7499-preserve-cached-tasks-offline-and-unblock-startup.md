---
pr: 7499
title: "fix(web): preserve cached tasks offline and unblock startup"
date: 2026-10-05
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/grouped-items-offline.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-items.ts"
  - "apps/web/src/lib/queries/soup/quick-access-pending.test.tsx"
  - "apps/web/src/lib/queries/soup/quick-access-skills.ts"
  - "docs/AGENT_GUIDE/navigation.md"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: enriched
---

# fix(web): preserve cached tasks offline and unblock startup

[#7499](https://github.com/macro-inc/macro/pull/7499), merged 2026-10-05.

## Symptom

Grouped Tasks could replace cached rows with a load error while offline. Pending skills discovery could also leave the app shell blank.

## Root cause

`grouped-items.ts` surfaced transport errors even with current-query data. Quick Access read the skills query before it was ready, suspending its parent.

## Fix

The grouped query retains current-input cached data on transient transport failures and still surfaces response errors or misses. `quick-access-skills.ts` gates the optional query read with `queryReadyGate`.

## How it was found

Regression tests reproduced the cached Tasks failure and a blank shell while holding the skills response.

## Prevention

`apps/web/src/lib/queries/soup/graphql/grouped-items-offline.test.ts` covers retained data and errors. `apps/web/src/lib/queries/soup/quick-access-pending.test.tsx` covers pending startup queries.

## Prior art

None found.

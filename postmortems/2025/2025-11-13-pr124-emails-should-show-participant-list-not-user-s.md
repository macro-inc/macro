---
pr: 124
title: "fix: emails should show participant list, not user's own name"
date: 2025-11-13
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
  - "js/app/packages/macro-entity/src/queries/email.ts"
  - "js/app/packages/macro-entity/src/types/entity.ts"
severity: user-facing
source: enriched
---

# fix: emails should show participant list, not user's own name

[#124](https://github.com/macro-inc/macro/pull/124), merged 2025-11-13.

## Symptom

The email name field in Soup could show the signed-in user's own name instead of the other participants.

## Root cause

The email query in `queries/email.ts` did not pass participant addresses and names through to the email entity for the row to use.

## Fix

The query and email entity type carry parallel participant email and name lists. `EntityWithEverything.tsx` skips the signed-in user and renders participant first names, preferring a profile display name and falling back to the email participant name.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

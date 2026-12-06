---
pr: 396
title: "fix: correctly handle display name when user is only participant in email"
date: 2025-12-01
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
  - "js/app/packages/macro-entity/src/queries/dss.ts"
  - "js/app/packages/macro-entity/src/queries/email.ts"
  - "js/app/packages/macro-entity/src/types/entity.ts"
severity: user-facing
source: enriched
---

# fix: correctly handle display name when user is only participant in email

[#396](https://github.com/macro-inc/macro/pull/396), merged 2025-12-01.

## Symptom

An email whose sole participant was the signed-in user showed no participant name.

## Root cause

The name memo in `macro-entity/src/components/EntityWithEverything.tsx` dropped the current user's address unconditionally, leaving an empty name set for a one-person thread.

## Fix

The memo returns `me` when the sole participant is the signed-in user. The email and DSS query mappers now supply paired email and name values, and the memo chooses a display name, contact name, or address prefix for other participants.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#124](https://github.com/macro-inc/macro/pull/124): Changed how the same email participant list treats the signed-in user's name.

---
pr: 977
title: "fix: invalidate cached auth token before it expires"
date: 2026-01-13
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/Provider.tsx"
severity: user-facing
source: enriched
---

# fix: invalidate cached auth token before it expires

[#977](https://github.com/macro-inc/macro/pull/977), merged 2026-01-13.

## Symptom

The entity list and channels could stop loading after requests returned a 401 for an expired JWT.

## Root cause

`Provider.tsx` marked the cached auth query fresh for 60 minutes, matching the token's full lifetime and leaving no refresh margin.

## Fix

`Provider` changes the auth query's stale time to 55 minutes. The cached query becomes eligible for refresh five minutes before the token expires.

## How it was found

The PR body records 401 responses after JWT expiry.

## Prevention

No new regression test added.

## Prior art

None found.

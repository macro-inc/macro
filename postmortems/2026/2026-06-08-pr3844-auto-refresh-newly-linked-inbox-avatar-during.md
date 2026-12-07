---
pr: 3844
title: "fix(email): auto-refresh newly-linked inbox avatar during post-link sync"
date: 2026-06-08
area: "email"
crates: []
paths:
  - "js/app/packages/queries/email/link.ts"
severity: user-facing
source: enriched
---

# fix(email): auto-refresh newly-linked inbox avatar during post-link sync

[#3844](https://github.com/macro-inc/macro/pull/3844), merged 2026-06-08.

## Symptom

A newly linked inbox's avatar could remain blank until a manual refresh.

## Root cause

The avatar URL is written asynchronously, but the links query did not refetch during sync.

## Fix

In `queries/email/link.ts`, the query polls every two seconds while any link has status `SYNCING`. It stops polling when no inbox is syncing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

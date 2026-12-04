---
pr: 3681
title: "fix(email): gate per-inbox sync status label behind feature flag"
date: 2026-06-01
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/core/constant/featureFlags.ts"
severity: user-facing
source: backfilled
---

# fix(email): gate per-inbox sync status label behind feature flag

[#3681](https://github.com/macro-inc/macro/pull/3681), merged 2026-06-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Hides the per-inbox sync status label in multi-inbox settings behind a new `ENABLE_INBOX_SYNC_STATUS` flag (default off) because a SIGTERMed Init-phase backfill leaves inboxes stuck showing 'Syncing…' indefinitely. The Force sync button's 'SYNCING' disabled state is gated on the same flag so it doesn't appear permanently disabled; the `syncStatusLabel` helper and the `SyncStatus` API field are untouched so we can flip it back on once Init crash-recovery lands.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

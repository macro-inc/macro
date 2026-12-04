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
source: enriched
---

# fix(email): gate per-inbox sync status label behind feature flag

[#3681](https://github.com/macro-inc/macro/pull/3681), merged 2026-06-01.

## Symptom

Multi-inbox settings could show Syncing indefinitely and leave Force sync disabled.

## Root cause

An initial backfill interrupted by `SIGTERM` could leave the API status at `SYNCING`. `InboxRow` used that status for both its label and button condition.

## Fix

`Account.tsx` gates the status label and the status-based button disable condition on `ENABLE_INBOX_SYNC_STATUS`. The new flag defaults off.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

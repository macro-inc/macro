---
pr: 3844
title: "fix(email): auto-refresh newly-linked inbox avatar during post-link sync"
date: 2026-06-08
area: "email"
crates: []
paths:
  - "js/app/packages/queries/email/link.ts"
severity: user-facing
source: backfilled
---

# fix(email): auto-refresh newly-linked inbox avatar during post-link sync

[#3844](https://github.com/macro-inc/macro/pull/3844), merged 2026-06-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Polls the links query while any inbox reports `sync_status: SYNCING` so a freshly-linked inbox's avatar (`photo_url`, written async by the sfs_uploader) fills in on its own without a manual refresh; polling self-terminates once no inbox is syncing, so steady-state/single-inbox users incur no extra fetches. Refreshing the newly-backfilled threads is deferred — the proper path is WS-driven invalidation off the already-merged `refresh_email` notification (tracked separately).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

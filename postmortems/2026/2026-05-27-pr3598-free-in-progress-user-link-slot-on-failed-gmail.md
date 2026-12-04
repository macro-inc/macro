---
pr: 3598
title: "fix(auth): free in_progress_user_link slot on failed Gmail OAuth callback"
date: 2026-05-27
area: "auth"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/oauth2/google.rs"
severity: user-facing
source: backfilled
---

# fix(auth): free in_progress_user_link slot on failed Gmail OAuth callback

[#3598](https://github.com/macro-inc/macro/pull/3598), merged 2026-05-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A failed OAuth callback in `/oauth2/google/callback` leaks its `in_progress_user_link` row. The row is only deleted downstream by `/email/init`, which is only reached when the callback succeeds and redirects with `?link_id=…`. Any `link_user` error (token exchange, cross-user account-merge guard, non-alreadyLinked FA errors) orphans the row, and orphans accumulate against the 5-per-user cap in `init_gmail_link_handler` until the 24h sweep. Best-effort delete on the error path so a failed attempt frees its own slot.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

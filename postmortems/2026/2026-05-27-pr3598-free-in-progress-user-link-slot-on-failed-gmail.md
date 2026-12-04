---
pr: 3598
title: "fix(auth): free in_progress_user_link slot on failed Gmail OAuth callback"
date: 2026-05-27
area: "auth"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/oauth2/google.rs"
severity: user-facing
source: enriched
---

# fix(auth): free in_progress_user_link slot on failed Gmail OAuth callback

[#3598](https://github.com/macro-inc/macro/pull/3598), merged 2026-05-27.

## Symptom

Repeated failed attempts to link an email account could exhaust the five in-progress link slots until cleanup.

## Root cause

`link_user` errors in `api/oauth2/google.rs` returned before reaching the successful redirect and downstream deletion of `in_progress_user_link`.

## Fix

Attempt to delete the row immediately when `link_user` fails. Log cleanup failures and still return the original link error.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3597](https://github.com/macro-inc/macro/pull/3597): It handled a different error path in the same account-link callback.

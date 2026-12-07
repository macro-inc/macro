---
pr: 1382
title: "fix: do not attempt to register user in passwordless flow"
date: 2026-02-06
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/login/passwordless.rs"
severity: user-facing
source: enriched
---

# fix: do not attempt to register user in passwordless flow

[#1382](https://github.com/macro-inc/macro/pull/1382), merged 2026-02-06.

## Symptom

Passwordless login could return an internal error during application registration.

## Root cause

`passwordless.rs` called `register_user` even though registration had moved to the `user.create.complete` webhook.

## Fix

Removed the inline registration call and its error branch from the passwordless handler. The webhook handles application registration.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

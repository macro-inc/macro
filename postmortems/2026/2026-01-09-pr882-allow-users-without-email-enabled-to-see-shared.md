---
pr: 882
title: "fix(email-service): Allow users without email enabled to see shared threads"
date: 2026-01-09
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email/src/inbound/axum/axum_impls.rs"
  - "rust/cloud-storage/email_service/src/api/email/threads/get.rs"
  - "rust/cloud-storage/email_service/src/api/email/threads/mod.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): Allow users without email enabled to see shared threads

[#882](https://github.com/macro-inc/macro/pull/882), merged 2026-01-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Users that don't have email enabled should be able to see shared threads. 

This didn't work previously as we had middleware for the Get Thread endpoint that required a Link to exist for the user. 

Adding new middleware that returns an Option<Link> for endpoints where a Link isn't necessarily required, and updating the logic in Get Thread to use the user_context macro_id when querying for thread access permissions if a Link doesn't exist for the user.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

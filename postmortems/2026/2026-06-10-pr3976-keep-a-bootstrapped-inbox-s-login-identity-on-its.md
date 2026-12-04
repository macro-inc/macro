---
pr: 3976
title: "fix(email): keep a bootstrapped inbox's login identity on its own user"
date: 2026-06-10
area: "email"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/oauth2/google.rs"
  - "rust/cloud-storage/email_service/src/api/email/init.rs"
severity: user-facing
source: backfilled
---

# fix(email): keep a bootstrapped inbox's login identity on its own user

[#3976](https://github.com/macro-inc/macro/pull/3976), merged 2026-06-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Bootstrapping an existing macro user's inbox (self-link bootstrap) attached the Google IdP link to the requester's FusionAuth user; since a Google identity binds to exactly one FusionAuth user and login resolves through that link, the mailbox owner could no longer sign in (observed with gabtest2@ on dev). The OAuth callback now attaches the IdP link to the mailbox owner's FusionAuth user when one exists, and init provisions the bootstrap link under the child's fusion id — delegated access continues to come from the macro_user_links edge.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

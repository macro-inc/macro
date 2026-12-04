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
source: enriched
---

# fix(email): keep a bootstrapped inbox's login identity on its own user

[#3976](https://github.com/macro-inc/macro/pull/3976), merged 2026-06-10.

## Symptom

An existing mailbox owner could no longer sign in after another user bootstrapped access to the inbox.

## Root cause

The OAuth link path attached the mailbox identity to the requester. Sign-in uses that same identity link, which is bound to one account.

## Fix

Resolve the existing mailbox owner's account in `authentication_service/src/api/oauth2/google.rs` and attach the identity there. Provision the inbox bootstrap link under the owning account in `init.rs`, while retaining the delegated-access relationship.

## How it was found

The PR body records the sign-in failure in the dev environment.

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 4514
title: "fix(auth): delete account race can permanently brick an account sso works macrodb user gone 401 everywhere"
date: 2026-07-06
area: "auth"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-60ae20b86b2837cc1008b8dde5e0c7d64ff472e76d5bb30995d389fd2901b489.json"
  - "rust/cloud-storage/authentication_service/src/api/webhooks/user/create_user_webhook.rs"
  - "rust/cloud-storage/authentication_service/src/api/webhooks/user/delete_user_webhook.rs"
  - "rust/cloud-storage/macro_db_client/src/user/delete_user.rs"
severity: user-facing
source: enriched
---

# fix(auth): delete account race can permanently brick an account sso works macrodb user gone 401 everywhere

[#4514](https://github.com/macro-inc/macro/pull/4514), merged 2026-07-06.

## Symptom

A race in account deletion could leave the account unusable.

## Root cause

`macro_db_client/src/user/delete_user.rs` deleted by user ID alone, without verifying that the row still belonged to the identity from the delete webhook.

## Fix

`delete_user_webhook.rs` passes the expected identity to `delete_user`, whose SQL now requires both IDs to match. `create_user_webhook.rs` rejects passwordless login through a secondary account link.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

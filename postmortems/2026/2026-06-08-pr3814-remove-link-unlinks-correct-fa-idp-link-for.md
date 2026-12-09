---
pr: 3814
title: "fix: remove_link unlinks correct FA IdP link for secondary inboxes"
date: 2026-06-08
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/internal/remove_link.rs"
  - "rust/cloud-storage/authentication_service/src/api/internal/remove_link/test.rs"
  - "rust/cloud-storage/authentication_service_client/src/unlink.rs"
  - "rust/cloud-storage/email_service/src/pubsub/link_manager/process.rs"
severity: user-facing
source: enriched
---

# fix: remove_link unlinks correct FA IdP link for secondary inboxes

[#3814](https://github.com/macro-inc/macro/pull/3814), merged 2026-06-08.

## Symptom

Disconnecting a secondary inbox could leave an identity-provider link behind. Passwordless sign-in to that address could then return 401.

## Root cause

`remove_link.rs` derived the email to unlink from the owner's ID, which identified the primary address. The caller could continue deleting the email link row after an unlink failure.

## Fix

Pass the linked address explicitly from the link manager and match it in `find_idp_link`. Treat a missing match as a successful no-op and propagate unlink errors before deleting the email link row.

## How it was found

_not recorded_

## Prevention

Added identity-provider link matching and query-parameter tests in `authentication_service/src/api/internal/remove_link/test.rs`.

## Prior art

- [#3640](https://github.com/macro-inc/macro/pull/3640): Also corrected the use of the owner ID in place of the linked email for secondary inboxes.

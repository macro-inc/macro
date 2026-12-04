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
source: backfilled
---

# fix: remove_link unlinks correct FA IdP link for secondary inboxes

[#3814](https://github.com/macro-inc/macro/pull/3814), merged 2026-06-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

remove_link derived the linked email from the owner's macro_id, so for a secondary (multi-inbox) link it resolved to the owner's primary email and never unlinked the secondary FusionAuth IdP link — leaving an orphaned IdP link with no email_links row, which then 401s passwordless logins to that address. Pass the linked email explicitly (`link.email_address`), make a not-found removal an idempotent no-op, and propagate the unlink error so a real failure no longer silently proceeds to delete the email_links row. Fixes macro task 019ea798.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

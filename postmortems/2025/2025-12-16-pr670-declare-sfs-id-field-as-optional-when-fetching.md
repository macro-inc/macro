---
pr: 670
title: "fix(email-service): Declare sfs_id field as optional when fetching attachments in upsert_message"
date: 2025-12-16
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/.sqlx/query-65fbbdc4a8b2ac4be0283f4297875cb62de647cebc07d42b93e58f35fb34e7bd.json"
  - "rust/cloud-storage/email_db_client/src/attachments/provider/mod.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Declare sfs_id field as optional when fetching attachments in upsert_message

[#670](https://github.com/macro-inc/macro/pull/670), merged 2025-12-16.

## Symptom

_not recorded_

## Root cause

The attachment query in `email_db_client/src/attachments/provider/mod.rs` selected `eas.sfs_id` without telling SQLx that the result can be null.

## Fix

`insert_attachments` aliases the selected field as `sfs_id?` so SQLx decodes it as optional. The change updates the stored SQLx query metadata for the aliased selection.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#568](https://github.com/macro-inc/macro/pull/568): Earlier explicit optional-field declaration in the same attachment query module.

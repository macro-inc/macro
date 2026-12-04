---
pr: 568
title: "fix(email-service): explicitly declare optional field"
date: 2025-12-11
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/.sqlx/query-9491067eb6bae0d2a08416f451d8535243c10f937e391557ba9123b565d49fcc.json"
  - "rust/cloud-storage/email_db_client/src/attachments/provider/mod.rs"
severity: user-facing
source: enriched
---

# fix(email-service): explicitly declare optional field

[#568](https://github.com/macro-inc/macro/pull/568), merged 2025-12-11.

## Symptom

The attachment provider query could error when the selected storage ID was absent.

## Root cause

The SQLx projection in `email_db_client/src/attachments/provider/mod.rs` did not explicitly mark `eas.sfs_id` as nullable.

## Fix

Alias the selected column as `"sfs_id?"` so SQLx handles it as optional. Refresh the associated offline query metadata.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 283
title: "fix(email-service): Contacts upload - exclude emails with a plus in them"
date: 2025-11-21
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/src/contacts/get.rs"
  - "rust/cloud-storage/email_service/src/pubsub/webhook/operations/upsert_message.rs"
  - "rust/cloud-storage/email_utils/src/lib.rs"
  - "rust/cloud-storage/email_utils/src/tests.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): Contacts upload - exclude emails with a plus in them

[#283](https://github.com/macro-inc/macro/pull/283), merged 2025-11-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This isn't great.


Exclude emails with a + in them from being imported into contacts

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/email_utils/src/tests.rs`

## Prior art

_not recorded_

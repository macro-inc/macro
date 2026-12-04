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
source: enriched
---

# fix(email-service): Contacts upload - exclude emails with a plus in them

[#283](https://github.com/macro-inc/macro/pull/283), merged 2025-11-21.

## Symptom

Email contact imports could include multiple entries that differed only by a plus alias.

## Root cause

In `email_db_client/src/contacts/get.rs` and the email webhook's `upsert_message.rs`, contact filtering used the original address strings, so plus-address variants remained distinct.

## Fix

Add `dedupe_emails` in `email_utils/src/lib.rs` to remove plus tags before deduplicating. Call it for stored contact exports and webhook recipients before filtering generic addresses.

## How it was found

_not recorded_

## Prevention

Add `dedupe_emails` tests in `email_utils/src/tests.rs` covering alias variants and distinct addresses.

## Prior art

None found.

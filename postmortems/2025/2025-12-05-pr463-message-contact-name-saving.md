---
pr: 463
title: "fix(email-service): Message contact name saving"
date: 2025-12-05
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/src/contacts/normalize.rs"
  - "rust/cloud-storage/email_db_client/src/contacts/normalize/tests.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Message contact name saving

[#463](https://github.com/macro-inc/macro/pull/463), merged 2025-12-05.

## Symptom

Provider-supplied email addresses could be shown as contact names in the recipient selector.

## Root cause

`normalize_contact` in `normalize.rs` retained the incoming display name after suffix removal even if the provider had populated it with an email address.

## Fix

`normalize_contact` now drops the name when `contains_email` detects an email pattern. Names that pass that check still go through `remove_name_suffix`.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/email_db_client/src/contacts/normalize/tests.rs` tests email detection in standalone and embedded strings and retains the name-suffix tests.

## Prior art

None found.

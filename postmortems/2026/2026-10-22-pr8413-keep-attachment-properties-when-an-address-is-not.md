---
pr: 8413
title: "fix(email): keep attachment properties when an address is not a user id"
date: 2026-10-22
area: "email"
crates:
  - "email_service"
paths:
  - "services/email_service/src/util/upload_attachment.rs"
  - "services/email_service/src/util/upload_attachment/test.rs"
severity: user-facing
source: enriched
---

# fix(email): keep attachment properties when an address is not a user id

[#8413](https://github.com/macro-inc/macro/pull/8413), merged 2026-10-22.

## Symptom

An imported email attachment could become a document without its source thread, subject,
or address properties.

## Root cause

`set_email_attachment_properties` parsed sender and recipient headers as user IDs with
`?` after creating the document. Any invalid address skipped the entire property write.

## Fix

`services/email_service/src/util/upload_attachment.rs` builds properties through
`email_attachment_property`, skipping invalid addresses while retaining the valid
recipients and other metadata. One rejected address no longer blocks the property write.

## How it was found

Email-service traces recorded 395 sender or recipient parse failures over seven days.

## Prevention

`services/email_service/src/util/upload_attachment/test.rs` covers property generation
with invalid header addresses.

## Prior art

None found.

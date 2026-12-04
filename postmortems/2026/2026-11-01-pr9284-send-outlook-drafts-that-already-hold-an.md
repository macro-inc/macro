---
pr: 9284
title: "fix(email): send Outlook drafts that already hold an attachment"
date: 2026-11-01
area: "email"
crates:
  - "email"
  - "email_api_client"
paths:
  - "crates/email/src/domain/mailbox/drafts.rs"
  - "crates/email/src/domain/mailbox/drafts/test.rs"
  - "crates/email_api_client/src/domain/models/draft.rs"
severity: user-facing
source: enriched
---

# fix(email): send Outlook drafts that already hold an attachment

[#9284](https://github.com/macro-inc/macro/pull/9284), merged 2026-11-01.

## Symptom

Sending an Outlook draft with an attachment could fail before delivery and show a false mailbox conflict.

## Root cause

The draft coordinator matched attachments by Content-ID but required the provider's size to equal the content bytes. The provider includes additional attachment properties in its size.

## Fix

`mailbox/drafts.rs` accepts a larger reported size for the same attachment. A smaller size, different name, or changed inline flag still identifies a mismatch.

## How it was found

_not recorded_

## Prevention

`crates/email/src/domain/mailbox/drafts/test.rs` updates attachment reconciliation coverage.

## Prior art

None found.

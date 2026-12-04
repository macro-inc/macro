---
pr: 10358
title: "fix(email): import Gmail signature images pasted from messages"
date: 2026-11-11
area: "email"
crates:
  - "email_service"
paths:
  - "docs/agent-guide/settings.md"
  - "services/email_service/src/api/email/settings/import_signature.rs"
  - "services/email_service/src/api/email/settings/import_signature/gmail_images.rs"
  - "services/email_service/src/api/email/settings/import_signature/gmail_images/test.rs"
  - "services/email_service/src/api/email/settings/patch.rs"
  - "services/email_service/src/util/process_pre_insert/sfs_map.rs"
  - "services/email_service/src/util/process_pre_insert/sfs_map/test.rs"
severity: user-facing
source: enriched
---

# fix(email): import Gmail signature images pasted from messages

[#10358](https://github.com/macro-inc/macro/pull/10358), merged 2026-11-11.

## Symptom

Importing a Gmail signature with images pasted from messages could fail with HTTP 422, and rehosted links with query parameters could stay pointed at the original URL.

## Root cause

Signature import tried to fetch mailbox-only images anonymously. The HTML extractor decoded URL entities while the rewrite compared against raw entity-encoded attributes.

## Fix

`gmail_images.rs` resolves embedded images through the linked mailbox and distinguishes retryable mailbox errors. The SFS rewrite matches decoded URLs so rehosted images replace the original references.

## How it was found

_not recorded_

## Prevention

`services/email_service/src/api/email/settings/import_signature/gmail_images/test.rs` and `src/util/process_pre_insert/sfs_map/test.rs` cover mailbox images and URL rewriting.

## Prior art

None found.

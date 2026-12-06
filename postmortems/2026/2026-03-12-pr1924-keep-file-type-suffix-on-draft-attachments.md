---
pr: 1924
title: "fix(email): Keep file type suffix on draft attachments"
date: 2026-03-12
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/drafts/add_attachment.rs"
severity: user-facing
source: enriched
---

# fix(email): Keep file type suffix on draft attachments

[#1924](https://github.com/macro-inc/macro/pull/1924), merged 2026-03-12.

## Symptom

Adding a file to an email draft could drop its filename extension.

## Root cause

`add_attachment.rs` assigned the basename returned by `FileType::split_suffix_match` to
the stored filename.

## Fix

`rust/cloud-storage/email_service/src/api/email/drafts/add_attachment.rs` still infers
the file type from the extension. It stores the original request filename with the
suffix intact.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

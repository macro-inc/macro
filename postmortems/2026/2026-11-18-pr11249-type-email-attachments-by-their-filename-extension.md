---
pr: 11249
title: "fix(email): type email attachments by their filename extension"
date: 2026-11-18
area: "email"
crates:
  - "email_service"
paths:
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/bin/backfill_gmail_attachments/upload.rs"
  - "services/email_service/src/util/upload_attachment.rs"
  - "services/email_service/src/util/upload_attachment/test.rs"
severity: user-facing
source: enriched
---

# fix(email): type email attachments by their filename extension

[#11249](https://github.com/macro-inc/macro/pull/11249), merged 2026-11-18.

## Symptom

Email attachments copied into Drive could open as unknown files, and names with multiple dots could be truncated.

## Root cause

`determine_file_metadata` chose the first extension for a broad MIME type and used the first dot to split the display name. Backfill duplicated the MIME-first logic.

## Fix

`upload_attachment.rs` prefers a recognized filename suffix and trims only that suffix for the document name. The Gmail attachment backfill calls the same helper.

## How it was found

_not recorded_

## Prevention

`services/email_service/src/util/upload_attachment/test.rs` covers filename and MIME type combinations.

## Prior art

- [#7893](https://github.com/macro-inc/macro/pull/7893): Fixed attachment document naming for the same Drive upload path.

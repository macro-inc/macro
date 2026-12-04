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
source: backfilled
---

# fix(email): type email attachments by their filename extension

[#11249](https://github.com/macro-inc/macro/pull/11249), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

When an email attachment is copied into Drive, `determine_file_metadata` took the file type from the first extension `mime_guess` lists for the attachment's MIME type, and used the filename only when the MIME type was unknown. For a broad MIME type that first entry is arbitrary: `text/plain` gives `asm` and `application/octet-stream` gives `aaf`. Neither is a Macro file type, so a `.txt` attachment, and the `.docx`, `.pdf` and `.zip` files mail clients send as `application/octet-stream`, were stored without a file type and opened in the unknown-file view. The same function named the document from the text before the first dot, so `Q3.final.pdf` became `Q3`. The Gmail attachment backfill had its own copy of the MIME-first logic.

## Fix

- **Name**: the filename without a Macro file type's extension, using `FileType::split_suffix_match` as document and folder uploads do; a filename without one keeps its whole name (`statement.final` sent as PDF stays `statement.final`).
- **File type**: the filename's Macro extension decides unless the MIME type names a different Macro file type, that is, its first `mime_guess` extension is itself a Macro type other than the filename's, and the MIME type is neither generic (`application/octet-stream`, or a zip container: `application/zip`, `application/x-zip-compressed`) nor the file type's own, nor one `mime_guess` lists the filename's extension for. So `.txt`, `.md` or `.ics` sent as `text/plain`, a `.csv` sent as `application/vnd.ms-excel` and a `.docx` sent as `application/zip` keep their type, while a `.xlsx`-named file sent as `application/pdf` stays a PDF: on dev such mismatches come from senders whose specific MIME type describes the content. Without a Macro extension the MIME type decides as before, then the filename's last extension. The heif/heic special case is kept, and the filename is trimmed before its extension is read.
- The Gmail attachment backfill calls the same `determine_file_metadata` instead of its own copy.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

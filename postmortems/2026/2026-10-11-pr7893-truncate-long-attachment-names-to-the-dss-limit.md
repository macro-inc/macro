---
pr: 7893
title: "fix(email): truncate long attachment names to the DSS limit"
date: 2026-10-11
area: "email"
crates:
  - "documents"
  - "email_service"
  - "model"
paths:
  - "Cargo.lock"
  - "crates/documents/src/domain/service.rs"
  - "crates/model/src/document.rs"
  - "services/email_service/Cargo.toml"
  - "services/email_service/src/util/upload_attachment.rs"
  - "services/email_service/src/util/upload_attachment/test.rs"
severity: user-facing
source: enriched
---

# fix(email): truncate long attachment names to the DSS limit

[#7893](https://github.com/macro-inc/macro/pull/7893), merged 2026-10-11.

## Symptom

Email attachments with long filename stems could be skipped during sync or backfill. Opening one on demand could return HTTP 500 after document storage rejected the name.

## Root cause

The stem from `determine_file_metadata` was unconstrained, while document storage limited names to 200 extended grapheme clusters.

## Fix

Share `MAX_DOCUMENT_NAME_GRAPHEMES` from `model::document`. Truncate the stem at a grapheme boundary in `upload_attachment.rs` before importing, and pass the extension separately.

## How it was found

The PR body describes repeated `DOCUMENT_NAME_TOO_LONG` errors in attachment worker and document storage logs.

## Prevention

Add boundary and Unicode cases in `services/email_service/src/util/upload_attachment/test.rs`, including combining marks, joined emoji and extension preservation.

## Prior art

None found.

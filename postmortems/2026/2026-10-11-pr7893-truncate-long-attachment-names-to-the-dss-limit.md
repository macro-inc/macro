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
source: backfilled
---

# fix(email): truncate long attachment names to the DSS limit

[#7893](https://github.com/macro-inc/macro/pull/7893), merged 2026-10-11.

## Symptom

Email attachments whose filename stem is longer than 200 grapheme clusters never become Macro documents. DSS's `import_email_attachment` rejects the name with `422 DOCUMENT_NAME_TOO_LONG`, and every caller of `upload_attachment` gives up:

- **Inbox sync** (`upsert_message.rs`) logs the error and skips the attachment.
- **Backfill** (`backfill_attachment.rs`) maps it to `ProcessingError::NonRetryable`, so the attachment is permanently skipped.
- **On-demand open** (`GET /email/attachments/{id}/document_id`) returns a 500.

## Root cause

`crates/documents/src/domain/service.rs` enforces `MAX_DOCUMENT_NAME_GRAPHEMES = 200` with `document_name.graphemes(true).count()` in `create_document`, `import_email_attachment`, rename and edit. `determine_file_metadata` in `services/email_service/src/util/upload_attachment.rs` sends the stem (everything before the first `.`) without any length check.

## Fix

- Move `MAX_DOCUMENT_NAME_GRAPHEMES` into `model::document`, so DSS and email-service share one limit. DSS behavior is unchanged.
- In `determine_file_metadata`, keep only the first `MAX_DOCUMENT_NAME_GRAPHEMES` grapheme clusters of the stem. It uses the same `unicode-segmentation` `graphemes(true)` call DSS validates with, and slices at a grapheme boundary, so it can't split a UTF-8 code point, a combining mark or a ZWJ emoji.
- The extension is sent separately as `file_type`, so truncation never touches it.

## How it was found

_not recorded_

## Prevention

All runs were in a clean worktree off `origin/main`, against a throwaway migrated Postgres, with `SQLX_OFFLINE` unset for tests.

- **New unit tests** in `upload_attachment/test.rs`, written data-driven through `determine_file_metadata`:
  - Short names and exactly-200-grapheme names are unchanged.
  - 250-unit names are cut to 200 units for ASCII, a two-byte char, `e` + combining acute, and a ZWJ family emoji. The extension stays `pdf`, and the result satisfies the DSS grapheme check.
- **The tests catch the bug**:
  - With truncation disabled, the long-name test fails.
  - With a naive `char_indices` truncation, it fails on the combining-mark case.
- `cargo test -p email_service --lib`: 129 passed.
- `cargo test -p model --lib document`: 18 passed.
- Other checks all pass:
  - `cargo clippy -p model -p documents -p email_service --all-features` with CI's `-Dwarnings -Dclippy::disallowed_methods`
  - `cargo clippy -p email_service --all-features --tests`
  - `cargo x deps --check`
  - `just check`

## Prior art

_not recorded_

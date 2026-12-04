---
pr: 11846
title: "fix(email): return the body from the single message read"
date: 2026-11-23
area: "email"
crates:
  - "email_db_client"
  - "email_e2e"
paths:
  - ".sqlx/query-71ef9b06e04090a62bb3f5a12710d9a31423d35e1ec85d0b0153c3e47fbcffac.json"
  - "crates/email_db_client/src/messages/get_parsed.rs"
  - "crates/email_e2e/tests/journey_reading.rs"
severity: user-facing
source: backfilled
---

# fix(email): return the body from the single message read

[#11846](https://github.com/macro-inc/macro/pull/11846), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

`GET /email/messages/{id}` selected `NULL` for `body_text` and `body_html_sanitized`, so `body_parsed` (derived from them) was null for every message read on its own. The SDK's `EmailMessage.body()` and `EmailDraft.body()` came back empty for every message, and so did forwards built from a message handle. The batch and thread reads already selected the bodies, so the same message read through them had its body.

## Fix

- `email_db_client::messages::get_parsed::get_parsed_message_by_id` selects `m.body_text, m.body_html_sanitized`, like the batch and thread reads.
- `.sqlx` entry regenerated; a stale comment in `journey_reading.rs` that said the single read has no body is corrected.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/journey_reading.rs`

## Prior art

_not recorded_

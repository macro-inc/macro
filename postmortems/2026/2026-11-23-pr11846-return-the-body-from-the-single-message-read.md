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
source: enriched
---

# fix(email): return the body from the single message read

[#11846](https://github.com/macro-inc/macro/pull/11846), merged 2026-11-23.

## Symptom

Reading a single email message returned no parsed body, leaving SDK message and draft bodies empty.

## Root cause

In `email_db_client/src/messages/get_parsed.rs`, `get_parsed_message_by_id` selected nulls for both body columns.

## Fix

Read `body_text` and `body_html_sanitized` from the message row. Regenerate the SQLx metadata for the single-message query.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

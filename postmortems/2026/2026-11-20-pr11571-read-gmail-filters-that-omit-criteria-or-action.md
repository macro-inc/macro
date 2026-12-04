---
pr: 11571
title: "fix(email): read Gmail filters that omit criteria or action"
date: 2026-11-20
area: "email"
crates:
  - "email_api_client"
  - "gmail_client"
  - "models_email"
paths:
  - "Cargo.lock"
  - "crates/email_api_client/src/outbound/gmail/blocklist.rs"
  - "crates/email_api_client/src/outbound/gmail/test/blocklist.rs"
  - "crates/email_api_client/src/outbound/gmail/test/fixtures/filters_without_criteria_or_action.json"
  - "crates/gmail_client/AGENTS.md"
  - "crates/gmail_client/Cargo.toml"
  - "crates/gmail_client/src/error.rs"
  - "crates/gmail_client/src/error/test.rs"
  - "crates/gmail_client/src/filters.rs"
  - "crates/gmail_client/src/filters/test.rs"
  - "crates/gmail_client/src/lib.rs"
  - "crates/models_email/src/gmail/filters.rs"
severity: user-facing
source: enriched
---

# fix(email): read Gmail filters that omit criteria or action

[#11571](https://github.com/macro-inc/macro/pull/11571), merged 2026-11-20.

## Symptom

Some connected mailboxes could never load blocked senders or finish a queued sender block or unblock.

## Root cause

The Gmail filter model treated criteria and action as required. One response entry missing either field caused the entire list to fail decoding.

## Fix

The filter model tolerates omitted fields, and `email_api_client/src/outbound/gmail/blocklist.rs` still sets the fields it needs for blocker writes. The Gmail client adds path-aware decode errors and distinguishes truncated responses from schema errors.

## How it was found

Queued changes remained in retry, and list decoding failed on omitted filter fields.

## Prevention

`email_api_client/src/outbound/gmail/test/blocklist.rs` and its filter fixture cover omitted fields. `gmail_client/src/filters/test.rs` and `src/error/test.rs` cover parsing and error classification.

## Prior art

None found.

---
pr: 2216
title: "fix(email): include status code and error body in Gmail API error messages"
date: 2026-03-26
area: "email"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/gmail_client/Cargo.toml"
  - "rust/cloud-storage/gmail_client/src/history.rs"
  - "rust/cloud-storage/gmail_client/src/labels.rs"
  - "rust/cloud-storage/gmail_client/src/lib.rs"
  - "rust/cloud-storage/gmail_client/src/messages.rs"
  - "rust/cloud-storage/gmail_client/src/profile.rs"
  - "rust/cloud-storage/gmail_client/src/threads.rs"
  - "rust/cloud-storage/gmail_client/src/watch.rs"
severity: user-facing
source: enriched
---

# fix(email): include status code and error body in Gmail API error messages

[#2216](https://github.com/macro-inc/macro/pull/2216), merged 2026-03-26.

## Symptom

Client errors from the Gmail API omitted the response-body detail needed to investigate upstream failures.

## Root cause

The Gmail client used `error_for_status()` with contextual messages but did not read the error response body.

## Fix

The Gmail client reads the HTTP status and body on unsuccessful responses across message, label, thread, history, profile, and watch calls. Its shared helper redacts email addresses and caps the body before including it in an error.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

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
source: backfilled
---

# fix(email): include status code and error body in Gmail API error messages

[#2216](https://github.com/macro-inc/macro/pull/2216), merged 2026-03-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Replaced all `response.error_for_status().context("Gmail API returned an error status...")` patterns in `gmail_client` with explicit status + body extraction
- Error messages now include the HTTP status code (e.g. 403, 429, 500) and the full error body returned by the Gmail API
- Affected files: messages.rs, labels.rs, threads.rs, history.rs, profile.rs, watch.rs

## How it was found

_not recorded_

## Prevention

- [ ] Deploy to staging and trigger Gmail API errors (e.g. expired token, rate limit) to verify error logs now contain status codes and error bodies
- [ ] Verify normal happy-path email operations still work correctly

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_

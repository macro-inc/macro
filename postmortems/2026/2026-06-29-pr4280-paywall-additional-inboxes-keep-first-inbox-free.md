---
pr: 4280
title: "fix(gmail): paywall additional inboxes, keep first inbox free"
date: 2026-06-29
area: "gmail"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/link/gmail.rs"
  - "rust/cloud-storage/authentication_service/src/api/link/gmail/test.rs"
severity: user-facing
source: enriched
---

# fix(gmail): paywall additional inboxes, keep first inbox free

[#4280](https://github.com/macro-inc/macro/pull/4280), merged 2026-06-29.

## Symptom

Free users could link additional inboxes after the inbox paywall was removed.

## Root cause

`init_gmail_link_handler` had no distinction between linking a first inbox and adding one to an account that already had an inbox.

## Fix

`rust/cloud-storage/authentication_service/src/api/link/gmail.rs` restores the professional gate for users with an existing inbox. `enforce_inbox_paywall` allows free users' first inbox and skips the existing-inbox check for professional users.

## How it was found

_not recorded_

## Prevention

`api/link/gmail/test.rs` covers first and additional inboxes for free users and verifies that professional users skip the inbox lookup.

## Prior art

- [#4277](https://github.com/macro-inc/macro/pull/4277): Removed the prior blanket gate to restore free inbox linking.

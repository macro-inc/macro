---
pr: 1823
title: "fix(email): Recursion limit"
date: 2026-03-06
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "rust/cloud-storage/email_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(email): Recursion limit

[#1823](https://github.com/macro-inc/macro/pull/1823), merged 2026-03-06.

## Symptom

The email service hit a compiler recursion error.

## Root cause

Both email service binaries used the default compiler recursion limit.

## Fix

`email_service/src/main.rs` and `email_service/src/bin/pubsub_workers/pubsub_workers.rs` raise the crate recursion limit to 256.

## How it was found

The PR body records a recursion error.

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 11421
title: "fix(email): pass the stream kind in the CRM cleanup mailbox test"
date: 2026-11-19
area: "email"
crates:
  - "email"
paths:
  - "crates/email/src/outbound/mailbox_pg/test/crm_cleanup.rs"
severity: user-facing
source: enriched
---

# fix(email): pass the stream kind in the CRM cleanup mailbox test

[#11421](https://github.com/macro-inc/macro/pull/11421), merged 2026-11-19.

## Symptom

The email crate's tests failed to compile after merging main.

## Root cause

`claim_stream` gained a stream-kind argument, but the CRM cleanup test still passed only the lease ID.

## Fix

`mailbox_pg/test/crm_cleanup.rs` passes `StreamKind::MailFolder`. The test matches the updated signature and claims the intended stream.

## How it was found

The email test build caught the arity mismatch.

## Prevention

`crates/email/src/outbound/mailbox_pg/test/crm_cleanup.rs` updates the existing cleanup test.

## Prior art

- [#11378](https://github.com/macro-inc/macro/pull/11378): Added the affected CRM cleanup test.

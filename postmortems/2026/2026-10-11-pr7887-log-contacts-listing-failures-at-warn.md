---
pr: 7887
title: "fix(email): log contacts listing failures at warn"
date: 2026-10-11
area: "email"
crates:
  - "email_api_client"
  - "gmail_client"
paths:
  - "crates/email_api_client/src/domain/service/contacts.rs"
  - "crates/gmail_client/src/contacts.rs"
  - "crates/gmail_client/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(email): log contacts listing failures at warn

[#7887](https://github.com/macro-inc/macro/pull/7887), merged 2026-10-11.

## Symptom

Each recovered contacts sync token expiry generated three error logs. Missing contacts scopes also produced repeated error logs.

## Root cause

The contacts listing calls were instrumented with error-level logging at each client layer even when callers recovered or skipped the failure.

## Fix

Use warn-level error instrumentation in `gmail_client/src/contacts.rs` and the contacts client wrappers. Preserve the existing cursor error mapping and full resync behavior.

## How it was found

Logs showed a corresponding full sync retry for all 4,590 observed token expirations.

## Prevention

No new regression test added.

## Prior art

None found.

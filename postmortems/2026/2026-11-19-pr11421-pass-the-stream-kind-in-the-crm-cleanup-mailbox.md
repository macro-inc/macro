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
source: backfilled
---

# fix(email): pass the stream kind in the CRM cleanup mailbox test

[#11421](https://github.com/macro-inc/macro/pull/11421), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Outlook live pass change gave `claim_stream` a stream kind argument, and a CRM cleanup test that merged the same evening still called it with the lease id alone, so the email crate's tests stopped compiling on main and every pull request's test job fails on its merge with main. The test now claims a `MailFolder` stream, as the other mailbox tests do.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

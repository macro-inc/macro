---
pr: 6133
title: "fix(email): preserve UTF-8 in misdeclared Gmail bodies"
date: 2026-09-02
area: "email"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/src/outbound/gmail/convert/payload.rs"
  - "crates/email_api_client/src/outbound/gmail/convert/payload/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): preserve UTF-8 in misdeclared Gmail bodies

[#6133](https://github.com/macro-inc/macro/pull/6133), merged 2026-09-02.

## Symptom

_not recorded_

## Root cause

Some Gmail message parts contain valid UTF-8 bytes while declaring a legacy single-byte charset. The payload converter always trusted that declaration, so the UTF-8 bytes for a bullet were decoded as Windows-1252 and rendered as `â€¢`.

## Fix

- prefer valid UTF-8 body bytes over conflicting legacy single-byte charset declarations
- retain declared charset decoding when the body is not valid UTF-8
- add a regression test for Windows-1252-labeled HTML that previously rendered bullets as mojibake

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

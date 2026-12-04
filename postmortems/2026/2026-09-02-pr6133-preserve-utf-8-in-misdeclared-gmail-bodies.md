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
source: enriched
---

# fix(email): preserve UTF-8 in misdeclared Gmail bodies

[#6133](https://github.com/macro-inc/macro/pull/6133), merged 2026-09-02.

## Symptom

Bullets and other characters appeared garbled in Gmail messages containing UTF-8 bytes labeled as a legacy single-byte charset.

## Root cause

The payload converter's `decode_part_text` trusted the single-byte declaration and decoded the UTF-8 bytes with that encoding.

## Fix

Prefer valid UTF-8 when the declared encoding is single-byte. In `payload.rs`, keep using the declared encoding for invalid UTF-8 and for supported multibyte encodings.

## How it was found

_not recorded_

## Prevention

Add `prefers_valid_utf8_over_a_misdeclared_single_byte_charset` in `email_api_client/src/outbound/gmail/convert/payload/test.rs` to check that the bullet survives parsing.

## Prior art

None found.

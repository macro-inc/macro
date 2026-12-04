---
pr: 4391
title: "fix(email): don't drop signature when replying to a signed message"
date: 2026-06-30
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email/src/domain/service/signature.rs"
  - "rust/cloud-storage/email/src/domain/service/signature/test.rs"
severity: user-facing
source: enriched
---

# fix(email): don't drop signature when replying to a signed message

[#4391](https://github.com/macro-inc/macro/pull/4391), merged 2026-06-30.

## Symptom

A reply to a signed message could go out without the replying user's signature even when signatures were enabled for replies.

## Root cause

`has_signature` matched signatures inside `.macro_quote`, so `maybe_inject_signature` treated the new reply as already signed.

## Fix

`email/src/domain/service/signature.rs` ignores signatures inside quoted content when checking whether to inject one. A signature in the reply itself still makes injection idempotent.

## How it was found

_not recorded_

## Prevention

`ignores_signature_inside_quoted_thread` in `email/src/domain/service/signature/test.rs` covers a reply quoting an existing signature.

## Prior art

None found.

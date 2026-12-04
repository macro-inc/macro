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
source: backfilled
---

# fix(email): don't drop signature when replying to a signed message

[#4391](https://github.com/macro-inc/macro/pull/4391), merged 2026-06-30.

## Symptom

`has_signature` — the idempotency guard for server-side signature injection — matched `.macro-email-signature` *anywhere* in the email body, including inside the quoted/forwarded thread (`.macro_quote`).

When replying to a message that already carried a signature, the quoted copy of that signature made the new reply look "already signed", so `maybe_inject_signature` short-circuited and the reply went out **without** the sender's signature — even with "add to replies & forwards" enabled. Compose was unaffected (it has no quote).

## Root cause

_not recorded_

## Fix

`has_signature` now ignores any `.macro-email-signature` nested under a `.macro_quote`; only a signature in the reply's *own* content gates idempotency. A signature baked in above the quote (an old client, or a re-send) is still detected, so the cutover/re-send protection is intact.

Added a regression test (`ignores_signature_inside_quoted_thread`).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

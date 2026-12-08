---
pr: 4444
title: "fix(email): blank line above injected signature, reply toolbar overlap, sticky dismiss"
date: 2026-07-02
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "rust/cloud-storage/email/src/domain/service/signature.rs"
  - "rust/cloud-storage/email/src/domain/service/signature/test.rs"
severity: user-facing
source: enriched
---

# fix(email): blank line above injected signature, reply toolbar overlap, sticky dismiss

[#4444](https://github.com/macro-inc/macro/pull/4444), merged 2026-07-02.

## Symptom

Received HTML signatures lacked a blank line above them. In the reply composer, Send could overlap the signature bar and a dismissed signature could reappear after typing.

## Root cause

The signature wrapper had no spacer, the reply toolbar's fixed height left too little room for Send, and the reply reset effect reran when a refetch recreated the same reply target.

## Fix

Add a blank line inside the removable signature wrapper in `signature.rs`. Let the toolbar size to its contents and key the signature reset on a memoized reply message ID in `BaseInput.tsx`.

## How it was found

The issues were observed while testing the preceding signature change end to end.

## Prevention

Add `separates_signature_from_message_with_blank_line` in `email/src/domain/service/signature/test.rs`.

## Prior art

- [#4442](https://github.com/macro-inc/macro/pull/4442): Signature change under test when these issues were found.

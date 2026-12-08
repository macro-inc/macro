---
pr: 14464
title: "fix(imap): only an invalid-ciphertext KMS error can mark IMAP credentials unreadable"
date: 2026-12-07
area: "imap"
crates:
  - "macro_kms"
  - "imap_engine"
paths:
  - "crates/email/imap_engine/outbound/src/crypto.rs"
  - "crates/email/imap_engine/outbound/src/crypto/test/fleet.rs"
  - "crates/platform/auth/macro_kms/AGENTS.md"
  - "crates/platform/auth/macro_kms/src/aws.rs"
  - "crates/platform/auth/macro_kms/src/direct/test.rs"
  - "crates/platform/auth/macro_kms/src/error.rs"
  - "crates/platform/auth/macro_kms/src/fake.rs"
  - "docs/architecture/imap-engine.md"
  - "postmortems/2026/2026-12-07-pr14464-only-an-invalid-ciphertext-kms-error-can-mark-imap.md"
severity: user-facing
source: written
---

# fix(imap): only an invalid-ciphertext KMS error can mark IMAP credentials unreadable

[#14464](https://github.com/macro-inc/macro/pull/14464), merged 2026-12-07.

## Symptom

None observed in production. After #14359, a KMS access denial, a disabled
or wrong key, or a KMS response without plaintext on one IMAP row could mark
that inbox's saved credentials unreadable, asking the owner to reconnect a
mailbox whose credentials were fine.

## Root cause

`macro_kms::KmsError` only exposed `is_retryable()`, and `from_sdk` turned
every non-throttling service error into one opaque refusal. `KmsCipher`
treated any non-retryable error as an invalid ciphertext and ran the canary
check, which a known-good blob passes, so a policy or key failure became
`CredentialsUnreadable` instead of the transient `CredentialsUnavailable`.

## Fix

`KmsError` carries a kind; only `InvalidCiphertextException` sets
`is_invalid_ciphertext()`. `decrypt_document` sends only that kind to the
canary check. `FakeKms` now classifies as `AwsKms` does in the cases it
models: a damaged blob or a different encryption context is an invalid
ciphertext, and a blob it sealed under another key is a refusal
(`IncorrectKeyException`). Blobs it did not seal are only ever invalid
ciphertext.

## How it was found

Code review on #14359.

## Prevention

The real-adapter fleet test feeds an access denial and an empty KMS response
for a row whose canary opens and asserts `CredentialsUnavailable`; the
direct-cipher test pins the wrong-context classification.

## Prior art

- #14359: the KMS refactor that introduced the non-retryable-means-invalid mapping.

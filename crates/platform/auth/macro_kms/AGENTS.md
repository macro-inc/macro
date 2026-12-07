# macro_kms

The one way to store a user or third-party secret in Postgres (CS-72): AWS KMS plus
AES-256-GCM, bound to a `Purpose`, a scheme version and an owner. Model caller:
`crates/ai/teammates/agent_api_keys/outbound/src/kms.rs` and its `kms/test.rs`. The other
features' hand-written ciphers move onto it one PR at a time.

## Scope

- `src/purpose.rs`: `Purpose`, `ContextKey` (kebab-case, checked at compile time).
  `src/context.rs`: `EncryptionContext` (`new`, `unmigrated`), its KMS map and
  associated data. `src/direct.rs`, `envelope.rs`, `wrapper.rs`: the three schemes.
- Owns the `Kms` port, `AwsKms`, `FakeKms` (`fake` feature) and the column types.
  Not here: each feature's purpose, keys, golden vectors, value normalization and
  plaintext encoding; they live with the feature.

## Recipes

- Add a secret beside its storage: declare `Purpose`, `SchemeVersion` and one
  `ContextKey` per owner id as consts; build the context in one function with
  `EncryptionContext::new`; seal with `DirectCipher` (≤ 4 KiB) or `EnvelopeCipher`;
  store `KmsCiphertext`/`SealedEnvelope` with `kms_key_id` and
  `encryption_version`; wire `AwsKms` only in the composition root; test with a
  literal KMS map asserted against `FakeKms::calls()`.
- Changing how stored rows are encrypted needs, in the caller's tests: the old map
  and associated data as literals, and a fixture sealed by the old code (fixed
  data key and nonce) that the new code opens.

## Checks

- `cargo test -p macro_kms --all-features`

## Gotchas

- Never change a stored purpose's name, keys, version or value normalization:
  its rows stop decrypting. A new layout is a new `SchemeVersion` plus a
  re-encryption migration.
- `EncryptionContext::unmigrated` is only for Microsoft refresh tokens, Codex
  connections, team_agents browser proxies and IMAP credentials, whose rows
  predate the standard layout.
- `open` refuses a row whose version differs from the context's before calling KMS.
- Decrypt uses the row's `kms_key_id` (`writer`/`reader`) or only the configured
  key (`pinned`, WhatsApp); keep each caller's choice.
- `KmsError` exposes retryability and explicit ciphertext rejection. Never log
  the AWS error detail.

Rules: `.agents/rules/rust/security.md` (CS-72).

---
name: pattern-encrypted-db
description: How user and third-party secrets (API keys, OAuth tokens, passwords for upstream services) are stored encrypted in Postgres here, with AWS KMS through `crates/macro_kms`. Load before adding a column that holds a secret, touching a KMS or AES-GCM call, migrating an existing cipher, or changing what a ciphertext is bound to.
---

# Encrypted DB pattern

A secret at rest is a KMS ciphertext bound to one owner. `crates/macro_kms`
does all of it: the KMS calls, AES-256-GCM for larger secrets, the encryption
context and associated data, and the column types. A feature adds a `Purpose`,
says which ids the ciphertext is bound to, and stores what the cipher returns.
KMS enforces the binding, so a row copied to another owner doesn't decrypt,
and CloudTrail records every read.

## Role model

`crates/agent_api_keys`: `src/outbound/kms.rs` (one `context()` builder, a
`writer` for the service that saves keys, a `reader` for the one that only
decrypts) and `src/outbound/pg.rs` (columns typed as `KmsCiphertext`,
`SchemeVersion`, `KmsKeyArn`), with the compatibility tests in
`src/outbound/kms/test.rs` and `src/outbound/pg/test.rs`. Role-model PR: #13195.

Don't copy the hand-written ciphers still on `main` (`cursor_api_key`,
`codex_connection`, `whatsapp_store_pg`, `mcp_auth_proxy`, the Microsoft token
cipher in `authentication_service`). Each spells its own context, and the
ast-grep ignore list names them until they move. The static-key AES in
`connectors` (`mcp_servers.credentials`) and `granola_sync` has no KMS and no
owner binding; never copy it.

## How we do it

- Add a variant to `macro_kms::Purpose` with a new purpose string. Its
  context layout is `Standard` and its AAD is `Canonical`; the legacy layouts
  exist only for rows written before the crate.
- Build the `EncryptionContext` in one function per feature from the owner's
  ids (`ContextKey::UserId`, `BotId`, …). Normalize ids (trim, case) before
  binding; a context that differs by one byte never decrypts again.
- Pick the scheme by size: `DirectCipher` (one `kms:Encrypt`, ≤ 4 KiB, the
  default), `EnvelopeCipher` (fresh data key per write, larger payloads), or
  `DataKeyWrapper` + `DataKey` (one key per owner sealing many small values).
- Store `SealedDirect` / `SealedEnvelope` fields in `bytea` columns plus
  `kms_key_id text` and `encryption_version smallint`, read with
  `AS "col: KmsCiphertext"` overrides so a plain `String` cannot be bound
  there. Codex-style JSONB envelopes use the type's serde form.
- Wire `AwsKms::new(&sdk_config)` in the composition root. A service that only
  reads gets `reader(kms)` and no key id; a writer gets
  `writer(kms, KmsKeyId)` from typed config ([pattern-config](../pattern-config/SKILL.md)).
- Plaintext lives in `SecretString` / `Plaintext` (zeroized, redacted
  `Debug`) or the feature's own redacting type. Use it immediately, never log,
  cache or return it.
- One CMK per IAM audience: a key the agent harness can decrypt must not also
  protect mailbox credentials.

## Rules

- [CS-72](../../rules/rust/security.md): secrets only through `macro_kms`.
- ast-grep `kms-only-through-macro-kms`: no `aws_sdk_kms` or `aes_gcm` outside
  the crate. Migrating a copy deletes its line from the rule's `ignores`.
- [Config](../../rules/config-and-service-urls.md): KMS key ids are Doppler
  config, read through `MacroConfig`.
- [Observability](../../rules/observability.md): `AwsKms` spans every call
  (`kms.encrypt`, `kms.decrypt`, `kms.generate_data_key`); add no fields that
  carry the secret.

## Gotchas

- Never change an existing purpose's context keys, values, version or AAD.
  Every row written under it becomes unreadable, and there is no recovery
  without the old spelling. A new scheme is a new `encryption_version`, read
  side by side with the old one.
- Migrating a hand-written cipher onto `macro_kms` must not re-encrypt rows or
  change keys: the registry already pins each legacy layout. Prove it with the
  tests below before deleting the old code.
- Deleting a row doesn't revoke the secret upstream; say so in disconnect UI.
- Locally, LocalStack provides the KMS keys (`tooling/xtask/crates/xtask_local/src/local/localstack.rs`);
  a new purpose with its own CMK adds an alias there and a Doppler key id.

## Test

- Cipher: `macro_kms::FakeKms` (dev-dependency feature `fake`) behaves like
  KMS: it refuses another key or context and records each call. Assert the
  exact `KmsCall`s with a literal context map, plus "a row moved to another
  owner does not decrypt" and "an unknown version is refused without a KMS
  call" (`agent_api_keys/src/outbound/kms/test.rs`).
- Storage: a `#[sqlx::test]` that inserts a row as plain `bytea`/`smallint`/
  `text` and reads it back byte for byte (`agent_api_keys/src/outbound/pg/test.rs`).
- Migrating a legacy cipher additionally needs the old-writes/new-reads gate:
  the purpose's golden context and AAD vectors in `macro_kms`, and for an
  envelope a fixture sealed by the old code with a fixed data key and nonce.
- `cargo test -p macro_kms --all-features` and the feature crate's tests with
  `SQLX_OFFLINE` unset ([pattern-sqlx](../pattern-sqlx/SKILL.md)).

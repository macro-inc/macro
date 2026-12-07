---
name: pattern-encrypted-db
description: "How user and third-party secrets (API keys, OAuth tokens, passwords for upstream services) are stored encrypted in Postgres here, with AWS KMS through `crates/platform/auth/macro_kms`. Load before adding a column that holds a secret, touching a KMS or AES-GCM call, migrating an existing cipher, or changing what a ciphertext is bound to."
---

# Encrypted DB pattern

A secret at rest is a KMS ciphertext bound to one owner. `crates/platform/auth/macro_kms`
does all of it: the KMS calls, AES-256-GCM for larger secrets, the encryption
context and associated data, and the column types. A feature declares a
`Purpose`, says which ids the ciphertext is bound to, and stores what the
cipher returns. Every feature spells its context the same way.
KMS enforces the binding, so a row copied to another owner doesn't decrypt,
and CloudTrail records every read.

## Role model

`crates/ai/teammates/agent_api_keys`: `outbound/src/kms.rs` (one `context()` builder, a
`writer` for the service that saves keys, a `reader` for the one that only
decrypts) and `outbound/src/pg.rs` (columns typed as `KmsCiphertext`,
`SchemeVersion`, `KmsKeyArn`), with the compatibility tests in
`outbound/src/kms/test.rs` and `outbound/src/pg/test.rs`.

Every KMS caller is on `macro_kms`. Four of them (`codex_connection`, the
Microsoft token cipher in `authentication_service`, `team_agents` browser
proxies, `imap_engine` credentials) build their context with `EncryptionContext::unmigrated`, because
their rows predate the standard layout; don't copy that. The static-key AES in
`connectors` (`mcp_servers.credentials`) and `granola_sync` has no KMS and no
owner binding; never copy it.

## How we do it

- Declare constants beside the storage code: `Purpose::new("agent-api-key")`,
  one `ContextKey::new("bot-id")` per owner id, and `SchemeVersion::new(1)`.
  Names are kebab-case, checked at compile time.
- Build the context in one function per feature with
  `EncryptionContext::new(PURPOSE, VERSION, &[(BOT_ID, &id), …])`. Normalize
  ids (trim, case) before binding; a context that differs by one byte never
  decrypts again.
- Pick the scheme by size: `DirectCipher` (one `kms:Encrypt`, ≤ 4 KiB, the
  default), `EnvelopeCipher` (fresh data key per write, larger payloads), or
  `DataKeyWrapper` + `DataKey` (one key per owner sealing many small values).
- Store `SealedDirect` / `SealedEnvelope` fields in `bytea` columns plus
  `kms_key_id text` and `encryption_version smallint`, read with
  `AS "col: KmsCiphertext"` overrides so a plain `String` cannot be bound
  there. Codex-style JSONB envelopes use the type's serde form.
- Wire `AwsKms::new(&sdk_config)` in the composition root. A writer gets
  `writer(kms, KmsKeyId)` from typed config ([pattern-config](../pattern-config/SKILL.md)).
  A service that only reads a `DirectCipher` or `EnvelopeCipher` secret gets
  `reader(kms)` and no key id. `DataKeyWrapper` has no reader: it is `writer`
  or `pinned`, since the process that unwraps a data key also generates it.
- Plaintext lives in `SecretString` / `Plaintext` (zeroized, redacted
  `Debug`) or the feature's own redacting type. Use it immediately, never log,
  cache or return it.
- One CMK per IAM audience: a key the agent harness can decrypt must not also
  protect mailbox credentials.

## Rules

- [CS-72](../../rules/rust/security.md): secrets only through `macro_kms`.
- ast-grep `kms-only-through-macro-kms`: no `aws_sdk_kms` or `aes_gcm` outside
  the crate. ast-grep `kms-unmigrated-context`: `EncryptionContext::unmigrated`
  only in the four files that read pre-standard rows.
- [Config](../../rules/config-and-service-urls.md): KMS key ids are Doppler
  config, read through `MacroConfig`.
- [Observability](../../rules/observability.md): `AwsKms` spans every call
  (`kms.encrypt`, `kms.decrypt`, `kms.generate_data_key`); add no fields that
  carry the secret.

## Gotchas

- Never change a stored purpose's name, keys, value normalization or version.
  Every row written under it becomes unreadable, and there is no recovery
  without the old spelling. A new scheme is a new `encryption_version`, read
  side by side with the old one until a backfill re-encrypts the old rows.
- Deleting a row doesn't revoke the secret upstream; say so in disconnect UI.
- The static-key AES columns (`mcp_servers.credentials`, Granola signing
  secrets) are not on `macro_kms`. Moving them is a re-encryption migration
  (dual-read: open with the static key, reseal with `macro_kms` under a new
  `encryption_version`, backfill, then drop the static key), still unplanned.
- Locally, LocalStack provides the KMS keys (`tooling/xtask/crates/xtask_local/src/local/localstack.rs`);
  a new purpose with its own CMK adds an alias there and a Doppler key id.

## Test

- Cipher: `macro_kms::FakeKms` (dev-dependency feature `fake`) behaves like
  KMS: it refuses another key or context and records each call. Assert the
  exact `KmsCall`s with a literal context map, plus "a row moved to another
  owner does not decrypt" and "an unknown version is refused without a KMS
  call" (`agent_api_keys/outbound/src/kms/test.rs`).
- Storage: a `#[sqlx::test]` that inserts a row as plain `bytea`/`smallint`/
  `text` and reads it back byte for byte (`agent_api_keys/outbound/src/pg/test.rs`).
- Changing how a feature encrypts additionally needs the old-writes/new-reads
  gate in that feature's tests: the literal context map and associated data
  bytes, and for an envelope a fixture sealed by the old code with a fixed data
  key and nonce (`codex_connection/outbound/src/cipher/test.rs`).
- `cargo test -p macro_kms --all-features` and the feature crate's tests with
  `SQLX_OFFLINE` unset ([pattern-sqlx](../pattern-sqlx/SKILL.md)).

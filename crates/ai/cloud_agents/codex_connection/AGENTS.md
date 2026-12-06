# codex_connection

Role model for `pattern-connected-accounts`; keep it exemplary, change the skill when you change the shape.

Owner-bound Codex OAuth connections: durable device login and KMS
envelope-encrypted credential storage and rotation for hosted Codex sessions.
The cloud-task client and ACP session live in `crates/ai/cloud_agents/codex_cloud_agents`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

- `src/outbound/cipher.rs`: `KmsStateCipher`, the whole state sealed in a
  `macro_kms::EnvelopeCipher` envelope; it unwraps with the key each row
  recorded. Its `context` spells the unprefixed KMS map and JSON-array
  associated data Codex rows were written with (`EncryptionContext::unmigrated`);
  `cipher/test.rs` is the compatibility gate.
- `codex_connections.encrypted_state` is `macro_kms::SealedEnvelope`'s serde
  form, byte vectors as JSON number arrays. Never change the context, the
  associated data or that shape: existing rows would stop decrypting.
- `ConnectionError` variants never carry credentials or provider response
  bodies; don't add an error case that does.
- `#![deny(missing_docs)]` applies to every public item.

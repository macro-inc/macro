# microsoft_oauth_grant_db_utils

Compatibility helpers that store and read opaque encrypted Microsoft OAuth
envelopes in the legacy `microsoft_oauth_grants` table, keyed by owner and
normalized email. Encryption, authorization and OAuth policy stay in the
caller; staged grant versions and refresh leases belong to
`services/authentication_service/src/outbound/microsoft/`.

## Gotchas

- Keep the schema test's explicit column allowlist aligned with migrations;
  review new columns to preserve the encrypted-only secret storage boundary.
- Replace a grant's envelope whole: ciphertext, data key, nonce, encryption
  version and KMS key id belong together.

## Checks

- `cargo test -p microsoft_oauth_grant_db_utils` with `SQLX_OFFLINE` unset and
  a migrated local database.

Design: [Outlook support](../../../docs/design/outlook-email-support.md).

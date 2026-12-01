# openbao_jwt_signer

## What it is

ES256 signing of the JWTs Macro services present to OpenBao's JWT auth method.
The private key never leaves its signer: deployed and local stacks sign through
a KMS key, and only tests hold a key in memory.

## Start here

- `src/lib.rs`: the `JwtSigner` seam, `SignError`, and `es256_jwt`, which builds
  `header.claims.signature` under an `openbao.jwt.sign` span (`signer`, `outcome`).
- `src/kms.rs`: `KmsKeyId` and `KmsJwtSigner`.
- `src/local.rs`: `LocalJwtSigner`, tests and disposable fixtures only.

## Boundaries

- Depends on: `aws-sdk-kms`, `p256`.
- Used by: `crates/passwords` (team vault logins), `services/document_storage_service`
  (builds the `KmsJwtSigner` it hands to passwords).

## Checks

- `cargo test -p openbao_jwt_signer`
- The ignored LocalStack test: start LocalStack, set `PASSWORDS_TEST_LOCALSTACK_URL`,
  `cargo test -p openbao_jwt_signer -- --ignored`.

## Gotchas

- `KmsJwtSigner` hashes the signing input locally and sends only the SHA-256
  digest (`MessageType::Digest`); KMS returns DER, converted to JWS `r || s` with
  low `s`. One KMS `Sign` per `es256_jwt` call; callers cache the tokens they
  log in with, not the JWT.
- `KmsKeyId::parse` accepts a key ARN, or an `alias/...` name only when the
  caller allows aliases (local stacks). Its error names no variable: each
  caller's config layer names its own.
- No fallback signer and no private key in deployed config.

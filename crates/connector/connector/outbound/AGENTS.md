# connector_outbound

I/O adapters for the outbound ports (phase 1). Family guide: [`connector`](../AGENTS.md).

## Keys, secrets, tokens and system

- `seal::AesSealer` (AES-256-GCM, keys `service.sealer`), `vault::KmsVault`
  (`macro_kms` envelope bound to the user's SHA-256 and the connection),
  `secrets::{AwsSecrets, LocalSecrets}` (JSON shape in `src/secrets.rs`;
  `LocalSecrets` is local-only, behind a flag, never a fallback),
  `tokens::JwtMacroTokens` (`macro_auth`), `system::{SystemClock, OsIds}`.
- Never change the vault's purpose, context keys or version, the sealed JSON
  field names, or either byte layout: stored values stop opening.
- `macro_kms` can't tell an IAM denial from a refusal: a KMS key policy that
  denies the service makes every vault `open` `NeedsReauth`.
- Logs and errors name connection, provider and client IDs only; never the
  user (an email), a secret, or serde's message (it can quote values).
- Checks: `cargo test -p connector_outbound` runs every contract suite on
  these adapters (`AwsSecrets` through the real SDK on an in-process stub);
  `-- --ignored` reruns them on LocalStack KMS and Secrets Manager (needs
  Docker and `localstack/localstack:4`; fails loudly without them).

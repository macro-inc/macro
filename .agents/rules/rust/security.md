---
description: "Authorization and permission checks in backend code."
paths:
  - "crates/**/*.rs"
  - "services/**/*.rs"
  - "tooling/**/*.rs"
globs: "crates/**/*.rs,services/**/*.rs,tooling/**/*.rs"
alwaysApply: false
---

# Rust security and permissions

- **CS-36** Permission grants are stateless HTTP endpoints, not channel messages
  — in-memory channel flows don't survive reconnects.
- **CS-37** Mint narrowly-scoped tokens instead of forwarding the user's full
  JWT downstream — least privilege by construction. A program calling Macro
  APIs for a person gets a scoped Macro API token (`pattern-scoped-jwt` skill).
- **CS-38** Tool responses must be valid members of the message chain — include
  `tool_call_id` and required chain metadata.
- **CS-39** Pin third-party GitHub Actions to a commit SHA, not a movable tag.
- **CS-72** Store user or third-party secrets only through
  `crates/platform/auth/macro_kms`, modelled on `crates/ai/teammates/agent_api_keys`
  (`outbound/src/kms.rs`, `outbound/src/pg.rs`): declare `Purpose` and
  `ContextKey` constants, bind the owner with `EncryptionContext::new`, and store
  `KmsCiphertext`/`SealedEnvelope` columns with `kms_key_id` and
  `encryption_version`. Use `DirectCipher` for secrets under 4 KB and
  `EnvelopeCipher` above that. Never call `aws_sdk_kms` or `aes_gcm` directly
  (ast-grep `kms-only-through-macro-kms`) or `EncryptionContext::unmigrated` in
  new code (`kms-unmigrated-context`), never use a static AES key, and never
  change a stored purpose's context (rows written under it become unreadable).
  Hold plaintext in `SecretString`/`Plaintext`, use it immediately, never log
  or cache it. Deleting the row doesn't revoke the secret upstream; say so in
  any disconnect UI.
- **CS-76** Every service URL is the public gateway, so internal-only routes
  share one router whose last `.layer` is
  `macro_authorization_inbound::require_internal`: it refuses everyone else
  before any route middleware runs. A route declared alone, whose prefix
  other routers share, ends its method router with
  `.layer(require_internal(..))`. ast-grep
  `rust-internal-routes-require-internal` checks every `nest` and `route` at
  `/internal` or under it, and refuses the path in a constant. Handlers keep
  their own `InternalOnly` extractor.

# passwords

Team credential vault hosted by `document_storage_service`: Postgres metadata/grants,
OpenBao values/TOTP keys. Narrower agent API in `src/domain/agent/` and
`src/inbound/agent_router.rs`; runtime relay in `packages/teammate/behavior/capabilities/secrets/`.
Design: [passwords](../../docs/design/passwords.md).

## Checks

- `cargo test -p passwords` and `cargo check -p document_storage_service`.
- `cargo test -p passwords -- --ignored` against a disposable OpenBao
  (`infra/local/openbao`) with `PASSWORDS_TEST_OPENBAO_{ADDRESS,SIGNING_KEY,`
  `PUBLIC_KEY}`, `BAO_TOKEN` and `DATABASE_URL` set.

## Gotchas

- No plaintext value, provider body, code, or untrusted credential-request text
  (`need`/`host`/`purpose`) in metadata, errors, `Debug`, spans or logs; call
  OpenBao only through `openbao_client`.
- Every writer of a live item bumps `revision`: `update_record.sql` updates by
  ctid without rechecking (`src/outbound/postgres/test/update_plan.rs`).
- Never add fields to metadata or grant JSON: deployed parsers reject unknown
  fields. Every reader shipped before the first `kind: agent` grant.
- Human admission reads `enable-passwords-v1` for the signed-in user and needs
  `User.isAgent=false`; agent admission reads both flags on the agent's
  responsible human. An unknown caller and a disabled rollout both get 404.
- Agent use needs a current Agent grant plus creator attribution or standing
  approval; human, team and folder grants never count. Channel asks
  (`POST credential-requests`, `vault.requestCredential`) settle in the same tx
  (`CardSettlement`/`settle_reviewed`); `passwords.credential_request.answered`
  is a hint only, never carrying values.
- Credential fetches need `x-macro-credential-delivery: 1` (the runtime's
  script relay strips it); mutations need `X-Macro-Passwords: 1`.
- Runtime contract: on `denied` or `revoked` stop, never retry; values reach
  only a runtime sink, never model context, cached ≤ 60 s by `version` and sent
  only over https to a pinned `use` host, redirects off.
- A 401/403 on a cached token re-runs the whole operation once: every
  `with_session` closure must be safe to re-run.
- Every OpenBao login JWT is ES256 from the one `LoginSigner` (`outbound/openbao/signer.rs`)
  over KMS (`KmsJwtSigner`, digest signing); no private key in config, no fallback signer.
- `OpenBaoVaultSetup` mirrors `infra/openbao`'s `provision_team` and
  `render_provisioner_policy` (change together). Missing namespace with values
  is `vault_needs_recovery`, never recreated.
- 180 s TOTP quarantine assumes OpenBao ≤ 90 s and 60 s token TTLs.
- Share one `PgRepository::new(pool)` (semaphore reserves half for reads). Lease
  contention is `vault_busy` (retryable, unlike `version_conflict`). Imports hold
  one team lease/batch. DB tests drain pool + `ItemLock::release` (no sleep).
- Membership changes and account deletion never erase items or move creators.
- `VaultChangeSink::publish` sends ids only, right after commit and before later
  fallible steps; it never fails or blocks the write.
- `crates/graphql_passwords` never names value-bearing types (`rust-passwords-graphql-no-secret-types`).

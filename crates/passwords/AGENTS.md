# passwords

The team credential vault, hosted by document_storage_service: Postgres holds
metadata and grants, OpenBao values and TOTP keys. Agents get a narrower vault
API (`src/domain/agent/`, `src/inbound/agent_router.rs`); their tools and the
runtime's credential relay live in `packages/teammate/behavior/capabilities/secrets/`.
Read the [passwords design](../../docs/design/passwords.md).

## Checks

- `cargo test -p passwords` and `cargo check -p document_storage_service`.
- `cargo test -p passwords -- --ignored` against a disposable OpenBao
  (`infra/local/openbao`) with `PASSWORDS_TEST_OPENBAO_{ADDRESS,SIGNING_KEY,`
  `PUBLIC_KEY}`, `BAO_TOKEN` and `DATABASE_URL` set.

## Gotchas

- No plaintext value, provider body or code in metadata, errors, `Debug`, spans
  or logs; call OpenBao only through `openbao_client` methods.
- Every writer of a live item bumps `revision`: `update_record.sql` updates by
  ctid without rechecking (`src/outbound/postgres/test/update_plan.rs`).
- Never add fields to metadata or grant JSON: deployed parsers reject unknown
  fields. Every reader shipped before the first `kind: agent` grant.
- Human admission reads `enable-passwords-v1` for the signed-in user and needs
  `User.isAgent=false`; agent admission reads both flags on the agent's
  responsible human. An unknown caller and a disabled rollout both get 404.
- Agent use needs a current Agent grant plus creator attribution or standing
  approval; human, team and folder grants never count.
- Credential fetches need `x-macro-credential-delivery: 1` (the runtime's
  script relay strips it); mutations need `X-Macro-Passwords: 1`.
- Runtime contract: on `denied` or `revoked` stop, never retry; values reach
  only a runtime sink, never model context, cached ≤ 60 s by `version` and sent
  only over https to a pinned `use` host, redirects off.
- A 401/403 on a cached token re-runs the whole operation once: every
  `with_session` closure must be safe to re-run.
- `OpenBaoVaultSetup` mirrors `infra/openbao`'s `provision_team` and
  `render_provisioner_policy`; change them together. A missing namespace for a
  team with values is `vault_needs_recovery`, never recreated.
- The 180 s TOTP quarantine assumes OpenBao requests ≤ 90 s and 60 s token TTLs.
- Share one `PgRepository::new(pool)`: its admission semaphore keeps half the
  pool for metadata reads. Lease contention is `vault_busy`, which clients
  retry, unlike `version_conflict`. Imports hold one team lease per batch.
- DB tests drain the pool between lease assertions and await
  `ItemLock::release`; never sleep.
- Membership changes and account deletion never erase items or move creators.
- `VaultChangeSink::publish` sends ids only, right after commit and before later
  fallible steps; it never fails or blocks the write.
- `crates/graphql_passwords` never names value-bearing types
  (`rust-passwords-graphql-no-secret-types`).

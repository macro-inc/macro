# passwords

## What it is

Passwords: the Macro-managed team credential vault, hosted by
document_storage_service. Postgres holds metadata and grants; OpenBao holds
values and TOTP keys. Agents use a narrower vault API for their own work.

## Start here

- `src/domain/service.rs`: human membership, grants, admin policy, recovery.
- `src/domain/agent/service.rs`, `src/inbound/agent_router.rs`: agent vault API.
- `src/outbound/openbao.rs` (+ `jwt.rs`, `token_cache.rs`): team login, KV, TOTP.
- `src/outbound/vault_setup/openbao.rs`: the per-team namespace provisioner.
- `src/outbound/postgres.rs`: metadata, durable intents, team leases.
- `docs/design/passwords.md`: model, ownership, OpenBao layout, imports.

## Scope

- Owns: items, folders, grants, activity, TOTP enrollments, imports and the
  agent vault API behind the teammates' `secrets` capability.
- Not here: agent tools, UI, the runtime's credential relay →
  `packages/teammate/behavior/capabilities/secrets/`.

## Checks

- `cargo test -p passwords` and `cargo check -p document_storage_service`.
- OpenBao tests: `cargo test -p passwords -- --ignored` with
  `PASSWORDS_TEST_OPENBAO_{ADDRESS,SIGNING_KEY,PUBLIC_KEY}`, `BAO_TOKEN` and
  `DATABASE_URL` set against a disposable OpenBao (`infra/local/openbao`).
- `python3 -m unittest discover -s infra/local/openbao -p 'test_*.py'`.
- Import load: `src/outbound/postgres/import/test/benchmark.md`.

## Gotchas

- No plaintext value, provider response body or code in metadata, errors,
  `Debug`, spans or logs. Call OpenBao only through `openbao_client` methods.
- Every writer of a live item bumps `revision`: `update_record.sql` updates by
  ctid and does not recheck later changes;
  `src/outbound/postgres/test/update_plan.rs` pins its plan.
- Never add fields to metadata or grant JSON: deployed parsers reject unknown
  fields (hence `credential_use` has its own column). Released v1 binaries
  reject `kind: agent` grants, so every reader must ship before the first one.
- Human admission reads `enable-passwords-v1` for the signed-in user only and
  requires `User.isAgent=false`. Agent admission reads both flags on the
  agent's responsible human; an unknown caller and a disabled rollout share 404.
- Agent use needs `G && (C || A)`: a current Agent grant plus creator
  attribution or standing approval. Human, team and folder grants never count.
- Credential fetches need `x-macro-credential-delivery: 1`, which the
  runtime's script relay strips so no script can send it.
- Runtime contract: search the vault before asking a person; on `denied` or
  `revoked` stop, never retry. Values and codes go only to a runtime sink, never
  model context. Cache a fetched credential in memory ≤ 60 s by `version`, drop
  it on `passwords.credential.changed`, and send it only over https to a pinned
  `use` host with redirects off.
- Mutations require `X-Macro-Passwords: 1`; responses are `private, no-store`.
- A 401/403 on a cached token re-runs the whole operation once, so every
  `with_session` closure must be safe to re-run.
- `OpenBaoVaultSetup` mirrors `infra/openbao`'s `provision_team` and
  `render_provisioner_policy`; change them together. A missing namespace for a
  team with values is `vault_needs_recovery` and is never recreated.
- The 180 s TOTP quarantine assumes OpenBao requests ≤ 90 s and 60 s token TTLs;
  review those bounds before shortening it.
- Build one shared `PgRepository::new(pool)`: its admission semaphore keeps
  half the pool for metadata reads. Lease contention is `vault_busy`, distinct
  from `version_conflict`; clients retry only contention.
- In DB tests, drain the pool between lease assertions (a dropped transaction
  queues its rollback) and await `ItemLock::release`; never sleep.
- Membership changes and account deletion never erase items or transfer
  creators. Erasure is acknowledged only by a GET 404 on the namespace.
- Imports hold one team lease for the batch; don't replace it with item locks.
  Limits are `password_import::vault` constants.
- Every committed metadata change calls `VaultChangeSink::publish` with ids
  only right after commit, before later fallible steps (audit, provider erase
  or read); staged intents and private favorites publish nothing, and publish
  never fails or blocks the write.
- `crates/graphql_passwords` consumes metadata reads/writes only and never
  names value-bearing types (`rust-passwords-graphql-no-secret-types`).

## Related

- Docs: [passwords design](../../docs/design/passwords.md),
  [agent teammates](../../docs/design/agent-teammates.md),
  `infra/local/openbao/README.md`
- SDK: `packages/sdk/src/entities/passwords/` (the agent-facing contract)

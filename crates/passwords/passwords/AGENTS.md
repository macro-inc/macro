# passwords

Team credential vault in `document_storage_service`: Postgres metadata/grants,
OpenBao values/TOTP keys. Agent API in `core/src/agent/` and
`inbound/src/agent_router.rs`; runtime relay in `packages/teammate/behavior/capabilities/secrets/`.
[Design](../../../docs/design/passwords.md). Layers: core, inbound, outbound.

## Checks

- `just rust-test -p 'passwords_*'`; `just rust-check -p document_storage_service`
- `just rust-test -p passwords_outbound -- --ignored` on a disposable OpenBao
  (`infra/local/openbao`) with `PASSWORDS_TEST_OPENBAO_{ADDRESS,SIGNING_KEY,`
  `PUBLIC_KEY}`, `BAO_TOKEN`, `DATABASE_URL`.

## Gotchas

- No plaintext value, provider body, code, or untrusted request text
  (`need`/`host`/`purpose`) in metadata, errors, `Debug`, spans or logs; call
  OpenBao only via `openbao_client`.
- Every live-item writer bumps `revision`: `update_record.sql` updates by
  ctid without rechecking (`outbound/src/postgres/test/update_plan.rs`).
- Never add fields to metadata or grant JSON: deployed parsers reject unknown
  fields. Every reader shipped before the first `kind: agent` grant.
- Human admission checks `enable-passwords-v1` + `User.isAgent=false`; agent
  admission checks both flags on the responsible human. Unknown/disabled → 404.
- Agent-created items default to Edit for the agent's owner (`User`) and creator
  (`Agent`), never `Team`; the owner manages them alongside team admins.
- Agent use needs an Agent grant plus creator attribution or standing approval;
  human/team/folder grants never count. Channel asks (`POST credential-requests`,
  `vault.requestCredential`) settle in-tx (`CardSettlement`/`settle_reviewed`);
  `passwords.credential_request.answered` is a hint only, never values.
- Credential fetches need `x-macro-credential-delivery: 1` (the runtime's
  script relay strips it); mutations need `X-Macro-Passwords: 1`.
- Runtime contract: on `denied`/`revoked` stop, never retry; values reach only a
  runtime sink, never model context, cached ≤ 60 s by `version`, sent only over
  https to a pinned `use` host (redirects off).
- 401/403 on a cached token retries the op once: every `with_session` closure
  must be idempotent.
- `OpenBaoVaultSetup` mirrors `infra/openbao`'s `provision_team` and
  `render_provisioner_policy` (change together). Missing namespace with values
  is `vault_needs_recovery`, never recreated.
- 180 s TOTP quarantine assumes ≤ 90 s OpenBao and 60 s token TTLs.
- Share one `PgRepository::new(pool)` (semaphore reserves half for reads). Lease
  contention is `vault_busy` (retryable, unlike `version_conflict`). Imports hold
  one team lease/batch. DB tests drain pool + `ItemLock::release` (no sleep).
- Membership changes/deletions never erase items or move creators.
- `VaultChangeSink::publish` sends ids only, right after commit and before later
  fallible steps; never fails or blocks the write.
- `graphql_passwords` never names value-bearing types (`rust-passwords-graphql-no-secret-types`).

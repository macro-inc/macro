# graphql_passwords

## What it is

Part of Passwords: the GraphQL inbound adapter for the vault's **metadata**
(items, folders, human grants, favorites, credential-use pins, agent access
review), which the web app reads and writes through its normalized cache.
Values never have a type here.

## Start here

- `src/context.rs`: `PasswordsGraphqlContext` (the `passwords` domain services)
  and `PasswordsViewer`, the vault actor DSS inserts only for a person's own
  session (`CredentialOrigin::Session`), as the REST routes require.
- `src/query.rs`: `resolve_password_vault`, composed as
  `GraphqlUser.passwordVault(id)` in `complete_graph`. A vault id is its team's
  id today; anything the viewer may not read is `null`.
- `src/objects.rs`: `PasswordVault`, `PasswordItem`, `PasswordFolder`,
  `PasswordAgentAccessRequest` (entities) and their embedded values.
- `src/mutation.rs`: `PasswordsMutationRoot`; replies carry the changed records
  with their ids, deletions as `GraphqlCacheDeletion`.
- `src/subscription.rs`: `PasswordsSubscriptionRoot` (`passwordVaultUpdates`)
  and `PasswordVaultHints`, the process's fan-out from `password_realtime`.
  `VaultReads` is the seam its tests stand in for.
- `src/lib.rs`: error codes the web reads (`retryable` only for contention and
  outages).

## Scope

- Owns: GraphQL types, inputs, the viewer read and metadata-only mutations.
- Not here: policy and storage → `crates/accounts/passwords`. Saves with values, TOTP
  seeds, imports, reveal/copy, usernames, codes, history and activity stay on
  REST: the web's mutation queue keeps queued variables on the device, so no
  input here may carry a secret.

## Boundaries

- Depends on: `passwords` (domain only), `graphql_common`, `password_events`,
  `password_realtime` (without its `kafka` feature), `broadcast`.
- Used by: `complete_graph`, `document_storage_service` (request data).

## Checks

- `cargo test -p graphql_passwords`
- `cargo test -p complete_graph --lib passwords`: the exact metadata field
  allowlist, `passwordVaultUpdates`' arguments, and the secret-name check over
  every `Password*` type.

## Gotchas

- Every resolver calls the domain services as the viewer's `Actor`; never read
  the vault's tables here.
- A new field fails `complete_graph`'s allowlist test on purpose: review that
  it is metadata, then add it there.
- A vault hint is only ids: every id is re-read as the subscriber's `Actor`,
  and one they can't see goes out as a deletion. Never put a hint's contents
  in a payload.
- `canGrantToAgent` reads the directory once per agent per vault read
  (`GrantTargets`), not per item.

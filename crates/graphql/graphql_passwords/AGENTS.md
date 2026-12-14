# graphql_passwords

The GraphQL adapter for the password vault's metadata (items, folders, human
grants, favorites, credential-use pins, agent access review), read and written
through the web's normalized cache. Values never have a type here. Policy and
storage are `crates/passwords`.

## Checks

- `just rust-test -p complete_graph --lib passwords`: the exact metadata field
  allowlist, `passwordVaultUpdates`' arguments and the secret-name check over
  every `Password*` type.

## Gotchas

- Saves with values, TOTP seeds, imports, reveal/copy, usernames, codes,
  history and activity stay on REST: the web's mutation queue keeps queued
  variables on the device, so no input here may carry a secret.
- A new field fails `complete_graph`'s allowlist test on purpose: review that
  it is metadata, then add it there.
- DSS inserts `PasswordsViewer` only for a person's own session
  (`CredentialOrigin::Session`), as the REST routes require. Every resolver
  calls the domain services as the viewer's `Actor`; never read the vault's
  tables here.
- A vault id is its team's id today; anything the viewer may not read is
  `null`. Mutation replies carry changed records with ids, deletions as
  `GraphqlCacheDeletion`; only contention and outages are `retryable`.
- A vault hint is only ids: every id is re-read as the subscriber's `Actor`,
  and one they can't see goes out as a deletion. Never put a hint's contents
  in a payload.
- `canGrantToAgent` reads the directory once per agent per vault read
  (`GrantTargets`), not per item.

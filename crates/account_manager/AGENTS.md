# account_manager

## What it is

Part of account security: lets an agent account (`User."isAgent"`) manage a
person's account. Either side asks in their DM, the other approves, and the
agent claims a credential once; the managed account revokes it from settings.

## Start here

- `src/domain/service.rs`: who may ask, respond, claim and revoke.
- `src/domain/models.rs`: the grant and its statuses.
- `src/outbound/pg_account_manager_repo.rs`: `account_manager_grants`; status
  changes are single conditional writes, so races resolve in the database.
- `src/outbound/dm_delivery.rs`: posts the request card and claim link.
- `src/inbound/axum_router.rs`: routes, mounted by `document_storage_service`.

## Scope

- Not here: authenticating with a manager credential → `macro_authorization`
  (`CredentialOrigin::AccountManager`, `AccountHolderOrInternal`); the card UI
  → `apps/web/src/features/account-manager`.

## Boundaries

- Depends on: `channels`, `messages`, `entity_access`, `macro_authorization`,
  `user_api_key` (credential format and hashing).

## Checks

- `cargo test -p account_manager --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- Asking, approving and claiming refuse an agent's program
  (`macro_authorization::is_program_run`, 403): approval hands another
  account a lasting credential. An agent asks and claims with its own API key,
  which signs no agent; declining, revoking and reads stay open to programs.
- The manager is always an agent and the managed account always a person:
  no chains, and no message can talk an agent into giving up its own account.
  Whichever side didn't ask responds; a manager may accept with its API key.
- A credential is a normal `mak_` key to the SDK but lives here, not in
  `"UserApiKey"`, so it never shows in the API Keys tab or counts toward its
  limit. Only its hash is stored.
- Every route here, and every `AccountHolderOrInternal` route (API keys, token
  exchange, bot tokens, pairing approval, account links, merges, deletion),
  refuses a manager credential. A new route that mints a lasting credential,
  changes who can sign in, or deletes the account must use that policy too.
- The card carries only the grant id (anyone can type message markup) and
  reads everything it shows from the server, which answers only the two
  accounts.
- Revocation stops the credential at once but doesn't undo what the manager
  already created (routines, webhooks).

## Related

- Rules: `.agents/rules/rust/security.md`

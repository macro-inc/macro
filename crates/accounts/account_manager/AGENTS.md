# account_manager

## What it is

Part of account security: lets an agent account (`User."isAgent"`) manage a person's
account. Either side asks in their DM, the other side approves, and the agent
claims a credential once. The managed account revokes it from settings.

## Start here

- `core/src/service.rs`: the rules: who may ask, respond, claim, and revoke.
- `core/src/models.rs`: the grant and its statuses.
- `outbound/src/pg_account_manager_repo.rs`: `account_manager_grants`; status
  changes are single conditional writes, so races resolve in the database.
- `outbound/src/dm_delivery.rs`: posts the request card and the claim link.
- `inbound/src/axum_router.rs`: HTTP routes, mounted by `document_storage_service`.

## Scope

- Owns: the `account_manager_grants` table's lifecycle.
- Not here: authenticating with a manager credential → `macro_authorization`
  (`CredentialOrigin::AccountManager`, `AccountHolderOrInternal`). Rendering the
  card → `apps/web/src/features/account-manager`.

## Boundaries

- Depends on: `channels`, `messages`, `entity_access`, `macro_authorization`,
  `user_api_key` (credential format and hashing).
- Used by: `services/document_storage_service`.

## Checks

- `cargo test -p account_manager_core -p account_manager_inbound -p account_manager_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- Asking for, approving (not declining) and claiming a grant refuse an agent's program (`macro_authorization::is_program_run`, 403): approving hands another account a lasting credential, and the claim returns it. An agent account asks and claims with its own API key, which signs no agent; declining and revoking stay open to programs.
- The manager is always an agent and the managed account is always a person, so
  there are no chains. An agent acts on what it reads, so a message could talk it
  into approving a request and giving up its account. Whichever side didn't ask
  responds; a manager may accept with its own API key.
- A credential is a normal `mak_` key to the SDK, but it lives here, not in
  `"UserApiKey"`, so it never appears in the API Keys tab or counts toward its
  limit. Only its hash is stored.
- Every route here refuses a manager credential, and so does each route using
  `AccountHolderOrInternal`: API keys, API token exchange, bot tokens, harness
  pairing approval, account links and merges, and account deletion. A new route
  that mints a credential that outlives its request, changes who can sign in, or
  deletes the account must use that policy too.
- `GET /account-managers` lists only approved and active managers of the
  caller's own account. `GET /account-managers/with/{counterparty_id}` returns
  the newest grant between the caller and one account, in either direction and
  any status (`{ grant: null }` when none), for a DM to show where the pair
  stands. Reads, like `GET /{id}`, stay open to programs.
- The card only carries the grant id, because anyone can type message markup. It
  reads everything it shows from the server, which answers only the two accounts.
- Revocation stops the credential immediately. It doesn't undo what the manager
  already created, such as routines or webhooks.

## Related

- Rules: `.agents/rules/rust/security.md`

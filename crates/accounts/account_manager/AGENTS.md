# account_manager

Lets an agent account manage a person's account: either side asks in their DM,
the other approves, the agent claims a credential once, and the managed account
revokes it from settings. Status changes in `pg_account_manager_repo.rs` are
single conditional writes, so races resolve in the database. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

Not here: authenticating with a manager credential → `macro_authorization`
(`CredentialOrigin::AccountManager`, `AccountHolderOrInternal`); the card UI →
`apps/web/src/features/account-manager`.

## Checks

- `cargo test -p account_manager_core -p account_manager_inbound -p account_manager_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- Asking, approving and claiming refuse an agent's program
  (`macro_authorization::is_program_run`, 403): approval hands another
  account a lasting credential. An agent asks and claims with its own API key,
  which signs no agent; declining, revoking and reads stay open to programs.
- A manager's credential counts as an agent's program, never the person
  (`CredentialAttribution::AccountManager`): every person-only guard refuses
  it, sends and creates need a quoted `userConfirmation`, and responses hide
  Macro sign-in emails from it.
- The manager is always an agent and the managed account a person: no chains.
  Whichever side didn't ask responds; a manager may accept with its API key.
- The person's side (asking to be managed, approving, renewing, rescoping)
  needs their session (`CallerSignIn::PersonalSession`); their API key, an API
  JWT or a program can't. The agent's side (asking, accepting, claiming) uses
  its own API key. Declining stays open to any credential.
- A manager must be the agent teammate (`team_agents`) of a team the person
  is on (`share_team`), checked at request, approval and claim. When either
  leaves, `macro_authorization` stops resolving the credential at once, and
  the next read, approval or claim of the grant revokes it (`settle`).
- Grant reads carry `managerProfile` (team, creator), not just a name.
- Status changes record grant events ([`outbound`](outbound/AGENTS.md));
  history and activity answer only the person's session.
- A credential is a `mak_` key stored here (hash only), not in `"UserApiKey"`:
  it isn't in the API Keys tab or its limit.
- Every route here and every `AccountHolderOrInternal` route refuses a
  manager, as must a new route that mints a credential, changes sign-in or
  deletes the account. The card reads all but the grant id from the server.
- A grant reaches only its `scopes` (`account_manager_scope`): asked for
  (default all but `mail_send`), chosen by the person on approve.
- Revocation stops the credential at once but undoes nothing: lasting,
  money-moving or permanent routes refuse a manager (`NotAccountManager`) and
  are `NEVER` in the scope catalog. Expiry, renewal, limits,
  team switch: [`core`](core/AGENTS.md).

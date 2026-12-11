# account_manager

Lets an agent account manage a person's account: either side asks in their DM,
the other approves (which activates the grant), the agent acts for the person
by delegation, and the managed account revokes it from settings. Status changes in `pg_account_manager_repo.rs` are
single conditional writes, so races resolve in the database. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

Not here: authenticating with a manager credential → `macro_authorization`
(`CredentialOrigin::AccountManager`, `AccountHolderOrInternal`); the card UI →
`apps/web/src/features/account-manager`.

## Checks

- `cargo test -p account_manager_core -p account_manager_inbound -p account_manager_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- Asking, approving and accepting refuse an agent's program
  (`macro_authorization::is_program_run`, 403): approval lets another account
  act as this one. An agent asks with its own API key, which signs no agent;
  declining, revoking and reads stay open to programs.
- A manager's credential (legacy key or delegation) counts as an agent's
  program, never the person: person-only guards refuse it, sends and creates
  need a quoted `userConfirmation`, and responses hide sign-in emails.
- The manager is always an agent and the managed account a person: no chains.
  Whichever side didn't ask responds. The person's side (asking, approving,
  renewing, rescoping) needs their own session
  (`CallerSignIn::PersonalSession`); the agent uses its own API key. Declining
  stays open to all.
- A manager must be the agent teammate (`team_agents`) of a team the person
  is on (`share_team`), checked at request, approval and accept. When either
  leaves, `macro_authorization` stops resolving the credential at once, and
  the next read, approval or accept of the grant revokes it (`settle`).
- Grant reads carry `managerProfile` (team, creator), not just a name.
- No credential is issued: approval activates the grant, and the agent sends
  its own user API key plus `x-macro-account-manager-grant: <grant id>`. The
  grant id is not a secret (it is in every DM card): the key proves the caller.
- Status changes record grant events ([`outbound`](outbound/AGENTS.md));
  history and activity answer only the person's session.
- Every route here and every `AccountHolderOrInternal` route refuses a
  manager, as must a new route that mints a credential, changes sign-in or
  deletes the account. The card reads all but the grant id from the server.
- A grant reaches only its `scopes` (`account_manager_scope`): asked for
  (default all but `mail_send`), chosen by the person on approve.
- Revocation stops the credential at once but undoes nothing: lasting,
  money-moving or permanent routes refuse a manager (`NotAccountManager`) and
  are `NEVER` in the scope catalog. Expiry, renewal, limits,
  team switch: [`core`](core/AGENTS.md).
